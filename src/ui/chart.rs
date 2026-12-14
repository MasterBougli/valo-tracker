//! Courbe de RR.

use super::*;

/// Couleur de la courbe de RR (contraste ≥ 3:1 sur le fond sombre).
pub(super) const SERIES: Color32 = Color32::from_rgb(0x33, 0x8c, 0xed);

/// Nom de la bande de 100 points qui commence à `base` (voir `history::ladder_value`).
pub(super) fn band_label(base: i64) -> String {
    if base < 2100 {
        tier_name(3 + (base / 100) as u32)
    } else {
        tf!("Immortel+ {} RR", "Immortal+ {} RR", base - 2100)
    }
}

/// Courbe de RR : une ligne, un point au bout avec son étiquette, des bandes
/// horizontales par rang, et une ligne verticale + infobulle au survol.
pub(super) fn rr_chart(ui: &mut Ui, points: &[RrPoint]) {
    let height = 220.0;
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let painter = ui.painter_at(rect);
    let visuals = ui.visuals();
    let text_color = visuals.text_color();
    let weak = visuals.weak_text_color();
    let grid = visuals.widgets.noninteractive.bg_stroke.color;
    let surface = visuals.panel_fill;
    let font = FontId::proportional(12.0);
    let small = FontId::proportional(11.0);

    let last = points[points.len() - 1];
    let end_text = rank_text(last.tier, last.rr);
    let end_galley = painter.layout_no_wrap(end_text, font.clone(), text_color);

    let min_v = points.iter().map(|p| p.value).min().unwrap_or(0);
    let max_v = points.iter().map(|p| p.value).max().unwrap_or(0);
    let lo = (min_v / 100) * 100;
    let hi = (max_v / 100 + 1) * 100;
    // La marge de gauche suit le nom de bande le plus long (« Immortel+ 300 RR »).
    let labels_width = (lo..hi)
        .step_by(100)
        .map(|base| painter.layout_no_wrap(band_label(base), font.clone(), weak).size().x)
        .fold(0.0, f32::max);
    let plot = Rect::from_min_max(
        rect.min + vec2((labels_width + 16.0).max(86.0), 8.0),
        rect.max - vec2(end_galley.size().x + 18.0, 20.0),
    );
    let n = points.len();
    let x_of = |i: usize| plot.left() + i as f32 / (n - 1) as f32 * plot.width();
    let y_of = |v: i64| plot.bottom() - (v - lo) as f32 / (hi - lo) as f32 * plot.height();

    // Bandes de rang : traits fins et discrets, nom du rang dans sa bande.
    let bands = ((hi - lo) / 100) as usize;
    let step = bands.div_ceil(8).max(1);
    for (i, base) in (lo..=hi).step_by(100).enumerate() {
        let y = y_of(base);
        painter.line_segment([pos2(plot.left(), y), pos2(plot.right(), y)], Stroke::new(1.0, grid));
        if base < hi && i % step == 0 {
            painter.text(
                pos2(plot.left() - 8.0, y_of(base + 50)),
                Align2::RIGHT_CENTER,
                band_label(base),
                font.clone(),
                weak,
            );
        }
    }

    let line: Vec<Pos2> = points
        .iter()
        .enumerate()
        .map(|(i, p)| pos2(x_of(i), y_of(p.value)))
        .collect();
    painter.line(line.clone(), Stroke::new(2.0, SERIES));

    let dot = |at: Pos2| painter.circle(at, 4.0, SERIES, Stroke::new(2.0, surface));
    let end = line[n - 1];
    dot(end);
    painter.galley(pos2(end.x + 10.0, end.y - end_galley.size().y / 2.0), end_galley, text_color);

    let now = history::now_millis();
    painter.text(
        pos2(plot.left(), plot.bottom() + 4.0),
        Align2::LEFT_TOP,
        history::relative_time(points[0].start_millis, now),
        small.clone(),
        weak,
    );
    painter.text(
        pos2(plot.right(), plot.bottom() + 4.0),
        Align2::RIGHT_TOP,
        history::relative_time(last.start_millis, now),
        small,
        weak,
    );

    // Survol : la ligne verticale se cale sur la partie la plus proche.
    let Some(pointer) = response.hover_pos() else {
        return;
    };
    let i = (((pointer.x - plot.left()) / plot.width()) * (n - 1) as f32)
        .round()
        .clamp(0.0, (n - 1) as f32) as usize;
    let at = line[i];
    painter.line_segment([pos2(at.x, plot.top()), pos2(at.x, plot.bottom())], Stroke::new(1.0, weak));
    dot(at);
    let p = points[i];
    response.on_hover_ui_at_pointer(|ui| {
        ui.label(RichText::new(rank_text(p.tier, p.rr)).strong());
        if p.placement {
            ui.label(RichText::new(t!("placement", "placement")).weak());
        } else {
            ui.label(RichText::new(format!("{:+} RR", p.earned)).color(rr_color(p.earned)));
        }
        ui.label(RichText::new(history::relative_time(p.start_millis, now)).weak());
    });
}

/// Petite courbe d'une valeur par partie (la plus ancienne à gauche), avec sa
/// moyenne en pointillés et une infobulle au survol.
pub(super) fn sparkline(ui: &mut Ui, title: &str, values: &[f32], labels: &[String], decimals: usize) {
    let n = values.len();
    if n < 2 {
        return;
    }
    let avg = values.iter().sum::<f32>() / n as f32;
    let last = values[n - 1];
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).weak());
        ui.label(RichText::new(format!("{last:.decimals$}")).strong());
        ui.label(RichText::new(tf!("moyenne {avg:.decimals$}", "average {avg:.decimals$}")).small().weak());
    });
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 64.0), Sense::hover());
    let painter = ui.painter_at(rect);
    let weak = ui.visuals().weak_text_color();
    let surface = ui.visuals().panel_fill;
    let plot = rect.shrink2(vec2(4.0, 6.0));
    let lo = values.iter().copied().fold(f32::INFINITY, f32::min);
    let hi = values.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let span = (hi - lo).max(f32::EPSILON);
    let x_of = |i: usize| plot.left() + i as f32 / (n - 1) as f32 * plot.width();
    let y_of = |v: f32| plot.bottom() - (v - lo) / span * plot.height();
    let y_avg = y_of(avg);
    painter.add(egui::Shape::dashed_line(
        &[pos2(plot.left(), y_avg), pos2(plot.right(), y_avg)],
        Stroke::new(1.0, weak),
        4.0,
        4.0,
    ));
    let line: Vec<Pos2> = values.iter().enumerate().map(|(i, v)| pos2(x_of(i), y_of(*v))).collect();
    painter.line(line.clone(), Stroke::new(2.0, SERIES));
    painter.circle(line[n - 1], 3.5, SERIES, Stroke::new(2.0, surface));
    let Some(pointer) = response.hover_pos() else { return };
    let i = (((pointer.x - plot.left()) / plot.width()) * (n - 1) as f32)
        .round()
        .clamp(0.0, (n - 1) as f32) as usize;
    painter.circle(line[i], 3.5, SERIES, Stroke::new(2.0, surface));
    response.on_hover_ui_at_pointer(|ui| {
        ui.label(RichText::new(format!("{title} {:.decimals$}", values[i])).strong());
        if let Some(l) = labels.get(i) {
            ui.label(RichText::new(l).weak());
        }
    });
}

/// Couleur de la piste derrière une barre de proportion.
fn track_color(ui: &Ui) -> Color32 {
    ui.visuals().widgets.noninteractive.bg_stroke.color.gamma_multiply(0.7)
}

/// Barre de progression arrondie de `width` x `height`, remplie à `fraction` (0 à 1).
pub(super) fn gauge(ui: &mut Ui, fraction: f32, width: f32, height: f32, fill: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let painter = ui.painter_at(rect);
    let radius = 3.0;
    painter.rect_filled(rect, radius, track_color(ui));
    let f = if fraction.is_finite() { fraction.clamp(0.0, 1.0) } else { 0.0 };
    if f > 0.0 {
        let w = (rect.width() * f).max(radius * 2.0).min(rect.width());
        painter.rect_filled(Rect::from_min_size(rect.min, vec2(w, rect.height())), radius, fill);
    }
}

/// Fine barre de proportion (6 px) centrée sur la hauteur de la ligne ; occupe
/// exactement `width` x hauteur de ligne.
pub(super) fn ratio_bar(ui: &mut Ui, fraction: f32, width: f32) {
    let row = ui.spacing().interact_size.y;
    let (rect, _) = ui.allocate_exact_size(vec2(width, row), Sense::hover());
    let painter = ui.painter_at(rect);
    let bar = Rect::from_center_size(rect.center(), vec2(width, 6.0));
    painter.rect_filled(bar, 3.0, track_color(ui));
    let f = if fraction.is_finite() { fraction.clamp(0.0, 1.0) } else { 0.0 };
    if f > 0.0 {
        let w = (width * f).max(6.0).min(width);
        painter.rect_filled(Rect::from_min_size(bar.min, vec2(w, 6.0)), 3.0, SERIES);
    }
}
