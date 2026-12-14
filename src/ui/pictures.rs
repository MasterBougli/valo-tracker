//! Images du jeu dans l'interface : portraits d'agents, insignes de rang,
//! cartes, armes et rôles. Les textures sont chargées à la demande depuis le
//! dossier d'images (voir [`crate::images`]) ; rien n'est téléchargé ici.

use super::*;
use crate::images::{self, Kind};
use eframe::egui::TextureHandle;
use std::cell::RefCell;
use std::collections::HashMap;

#[derive(Default)]
struct Cache {
    enabled: bool,
    version: u32,
    /// `None` : fichier absent ou illisible (réessayé quand de nouvelles images arrivent).
    textures: HashMap<String, Option<TextureHandle>>,
}

// Tout le dessin se fait sur le thread de la fenêtre.
thread_local! {
    static CACHE: RefCell<Cache> = RefCell::new(Cache::default());
}

/// À appeler à chaque image, avant de dessiner : réglage et arrivée de nouvelles images.
pub(super) fn sync(enabled: bool, version: u32) {
    CACHE.with_borrow_mut(|c| {
        if c.version != version {
            c.version = version;
            c.textures.retain(|_, t| t.is_some());
        }
        c.enabled = enabled;
    });
}

pub(super) fn enabled() -> bool {
    CACHE.with_borrow(|c| c.enabled)
}

fn texture(ctx: &egui::Context, file: &str) -> Option<TextureHandle> {
    CACHE.with_borrow_mut(|c| {
        if !c.enabled {
            return None;
        }
        if let Some(t) = c.textures.get(file) {
            return t.clone();
        }
        let loaded = load(ctx, file);
        c.textures.insert(file.to_string(), loaded.clone());
        loaded
    })
}

/// Hauteur gardée en mémoire : le double de la taille affichée, pas plus.
fn stored_height(file: &str) -> Option<u32> {
    match file.split('-').next()? {
        "tier" => Some(56),
        "role" | "weapon" => Some(40),
        _ => None,
    }
}

fn load(ctx: &egui::Context, file: &str) -> Option<TextureHandle> {
    let bytes = std::fs::read(images::dir()?.join(file)).ok()?;
    let mut img = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png)
        .ok()?
        .to_rgba8();
    if let Some(h) = stored_height(file).filter(|h| img.height() > *h) {
        let w = (img.width() as f32 * h as f32 / img.height() as f32).round().max(1.0) as u32;
        img = image::imageops::resize(&img, w, h, image::imageops::FilterType::Triangle);
    }
    let size = [img.width() as usize, img.height() as usize];
    let color = egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw());
    Some(ctx.load_texture(file, color, egui::TextureOptions::LINEAR))
}

/// Réserve `size` et y dessine l'image entière, calée à gauche. Rien si les
/// images sont désactivées ; la place reste réservée si l'image manque, pour
/// que les lignes d'un tableau restent alignées.
fn show(ui: &mut Ui, file: &str, size: egui::Vec2, tint: Option<Color32>, radius: u8) -> Option<egui::Response> {
    if !enabled() {
        return None;
    }
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    if ui.is_rect_visible(rect)
        && let Some(tex) = texture(ui.ctx(), file)
    {
        let ts = tex.resolution_vec2();
        let scale = (rect.width() / ts.x).min(rect.height() / ts.y);
        let drawn = ts * scale;
        let at = Rect::from_min_size(pos2(rect.left(), rect.center().y - drawn.y / 2.0), drawn);
        let mut image = egui::Image::from_texture(&tex).corner_radius(radius);
        if let Some(tint) = tint {
            image = image.tint(tint);
        }
        image.paint_at(ui, at);
    }
    Some(response)
}

/// Taille d'une vignette de carte dans une ligne de tableau.
pub(super) const THUMBNAIL: egui::Vec2 = vec2(58.0, 18.0);

/// Portrait carré de l'agent.
pub(super) fn agent_icon(ui: &mut Ui, content: &Content, agent_id: &str, size: f32) {
    if agent_id.is_empty() {
        return;
    }
    let file = images::file_name(Kind::Agent, &content.agent_name(agent_id));
    show(ui, &file, vec2(size, size), None, 4);
}

/// Insigne du rang.
pub(super) fn tier_icon(ui: &mut Ui, tier: u32, size: f32) {
    let file = images::file_name(Kind::Tier, &tier.to_string());
    show(ui, &file, vec2(size, size), None, 0);
}

/// Silhouette de l'arme, dans une case de largeur fixe. Rien pour « Capacités », « Couteau »…
pub(super) fn weapon_icon(ui: &mut Ui, content: &Content, key: &str, height: f32) {
    let file = content
        .real_weapon_name(key)
        .map(|name| images::file_name(Kind::Weapon, name))
        .unwrap_or_default();
    let tint = ui.visuals().text_color();
    show(ui, &file, vec2(height * 3.2, height), Some(tint), 0);
}

/// Icône d'un rôle (« Duelliste »…). `false` si elle n'est pas disponible
/// (images désactivées ou pas encore téléchargées) : le nom s'écrit alors en toutes lettres.
pub(super) fn role_icon(ui: &mut Ui, role: &str, size: f32) -> bool {
    let file = images::file_name(Kind::Role, role);
    if texture(ui.ctx(), &file).is_none() {
        return false;
    }
    let tint = ui.visuals().text_color();
    match show(ui, &file, vec2(size, size), Some(tint), 0) {
        Some(response) => {
            response.on_hover_text(role_label(role));
            true
        }
        None => false,
    }
}

/// Le nom du rôle dans la langue de l'interface (l'API le donne en français).
pub(super) fn role_label(role: &str) -> &str {
    match role {
        "Duelliste" => t!("Duelliste", "Duelist"),
        "Initiateur" => t!("Initiateur", "Initiator"),
        "Contrôleur" => t!("Contrôleur", "Controller"),
        "Sentinelle" => t!("Sentinelle", "Sentinel"),
        other => other,
    }
}

/// Bandeau de la carte, recadré pour remplir `size`. `false` s'il n'y a rien à montrer.
pub(super) fn map_banner(ui: &mut Ui, content: &Content, map_id: &str, size: egui::Vec2, radius: u8) -> bool {
    if !enabled() {
        return false;
    }
    let file = images::file_name(Kind::Map, &content.map_name(map_id));
    let Some(tex) = texture(ui.ctx(), &file) else {
        return false;
    };
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    if ui.is_rect_visible(rect) {
        // Garde le centre de l'image, coupe ce qui dépasse.
        let (wanted, real) = (size.x / size.y, tex.aspect_ratio());
        let uv = if real > wanted {
            let w = wanted / real;
            Rect::from_min_max(pos2((1.0 - w) / 2.0, 0.0), pos2((1.0 + w) / 2.0, 1.0))
        } else {
            let h = real / wanted;
            Rect::from_min_max(pos2(0.0, (1.0 - h) / 2.0), pos2(1.0, (1.0 + h) / 2.0))
        };
        egui::Image::from_texture(&tex)
            .uv(uv)
            .corner_radius(radius)
            .paint_at(ui, rect);
    }
    true
}
