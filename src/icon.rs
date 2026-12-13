//! Icône de l'application, dessinée par le code (pas de fichier image) :
//! un carré arrondi rouge avec un « V » blanc.

const RED: [f32; 3] = [255.0, 70.0, 85.0];
const WHITE: [f32; 3] = [255.0, 255.0, 255.0];

/// Pixels RGBA d'une icône carrée de `size` pixels.
pub fn rgba(size: u32) -> Vec<u8> {
    let s = size as f32;
    let radius = s * 0.22;
    let half_stroke = s * 0.075;
    // Les deux branches du V, en coordonnées relatives.
    let left = ((0.27, 0.27), (0.5, 0.75));
    let right = ((0.73, 0.27), (0.5, 0.75));

    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let p = (x as f32 + 0.5, y as f32 + 0.5);
            let background = (0.5 - rounded_square_distance(p, s, radius)).clamp(0.0, 1.0);
            let d = segment_distance(p, left, s).min(segment_distance(p, right, s));
            let glyph = (half_stroke + 0.5 - d).clamp(0.0, 1.0);
            for c in 0..3 {
                let v = RED[c] + (WHITE[c] - RED[c]) * glyph;
                out.push(v.round() as u8);
            }
            out.push((background * 255.0).round() as u8);
        }
    }
    out
}

/// Distance signée au bord du carré arrondi (négative à l'intérieur).
fn rounded_square_distance(p: (f32, f32), size: f32, radius: f32) -> f32 {
    let half = size / 2.0;
    let qx = (p.0 - half).abs() - (half - radius);
    let qy = (p.1 - half).abs() - (half - radius);
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    outside + qx.max(qy).min(0.0) - radius
}

fn segment_distance(p: (f32, f32), seg: ((f32, f32), (f32, f32)), size: f32) -> f32 {
    let (a, b) = ((seg.0.0 * size, seg.0.1 * size), (seg.1.0 * size, seg.1.1 * size));
    let (abx, aby) = (b.0 - a.0, b.1 - a.1);
    let (apx, apy) = (p.0 - a.0, p.1 - a.1);
    let t = ((apx * abx + apy * aby) / (abx * abx + aby * aby)).clamp(0.0, 1.0);
    let (dx, dy) = (apx - t * abx, apy - t * aby);
    (dx * dx + dy * dy).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_shape() {
        let size = 32;
        let px = rgba(size);
        assert_eq!(px.len(), (size * size * 4) as usize);
        let at = |x: u32, y: u32| &px[((y * size + x) * 4) as usize..][..4];
        assert_eq!(at(0, 0)[3], 0, "coin transparent");
        assert_eq!(at(16, 4)[3], 255, "fond opaque");
        assert_eq!(at(16, 4)[..3], [255, 70, 85], "fond rouge");
        assert_eq!(at(16, 23)[..3], [255, 255, 255], "pointe du V blanche");
    }
}
