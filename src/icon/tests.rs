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

/// Régénère `assets/valo-tracker.ico` (icône de l'exe) à partir du dessin :
/// `cargo test write_ico -- --ignored`.
#[test]
#[ignore]
fn write_ico() {
    const SIZES: [u32; 7] = [16, 24, 32, 48, 64, 128, 256];
    let images: Vec<Vec<u8>> = SIZES
        .iter()
        .map(|&size| {
            let mut out = Vec::new();
            let mut enc = png::Encoder::new(&mut out, size, size);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.set_compression(png::Compression::High);
            let mut w = enc.write_header().unwrap();
            w.write_image_data(&rgba(size)).unwrap();
            w.finish().unwrap();
            out
        })
        .collect();
    // En-tête ICO, une entrée par taille, puis les PNG.
    let mut ico = Vec::new();
    ico.extend_from_slice(&[0, 0, 1, 0]);
    ico.extend_from_slice(&(SIZES.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * SIZES.len() as u32;
    for (size, png) in SIZES.iter().zip(&images) {
        let side = if *size >= 256 { 0 } else { *size as u8 };
        ico.extend_from_slice(&[side, side, 0, 0]);
        ico.extend_from_slice(&1u16.to_le_bytes());
        ico.extend_from_slice(&32u16.to_le_bytes());
        ico.extend_from_slice(&(png.len() as u32).to_le_bytes());
        ico.extend_from_slice(&offset.to_le_bytes());
        offset += png.len() as u32;
    }
    for png in &images {
        ico.extend_from_slice(png);
    }
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets").join("valo-tracker.ico");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, &ico).unwrap();
    println!("{} : {} octets", path.display(), ico.len());
}
