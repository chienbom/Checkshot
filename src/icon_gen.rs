// Shared by the GUI (window icon) and build.rs (Windows .exe icon).
// Kept free of inner doc comments so it can be `include!`d.

/// RGBA pixels of a `size`×`size` icon.
#[allow(dead_code)]
pub fn rgba(size: u32) -> Vec<u8> {
    let s = size as f32;
    let mut out = vec![0u8; (size * size * 4) as usize];
    let c = s / 2.0;
    let corner = s * 0.22;
    for y in 0..size {
        for x in 0..size {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            // Rounded square mask (anti-aliased).
            let dx = (fx - c).abs() - (c - corner);
            let dy = (fy - c).abs() - (c - corner);
            let outside = (dx.max(0.0).powi(2) + dy.max(0.0).powi(2)).sqrt() + dx.max(dy).min(0.0) - corner;
            let mask = (0.5 - outside).clamp(0.0, 1.0);
            if mask <= 0.0 {
                continue;
            }
            // Vertical gradient background.
            let t = fy / s;
            let mut col = [
                lerp(0x3B as f32, 0x23 as f32, t),
                lerp(0x6C as f32, 0x45 as f32, t),
                lerp(0xF5 as f32, 0xC8 as f32, t),
            ];
            let r = ((fx - c).powi(2) + (fy - c).powi(2)).sqrt();
            let ring_outer = s * 0.36;
            let ring_inner = s * 0.29;
            // White lens ring.
            let ring = smooth(ring_outer - r) * smooth(r - ring_inner);
            // Aperture: six blades forming a hexagonal opening.
            let ang = (fy - c).atan2(fx - c);
            let sector = std::f32::consts::PI / 3.0;
            let a = (ang + sector * 0.5).rem_euclid(sector) - sector * 0.5;
            let hex_r = s * 0.12 / a.cos();
            let blade_zone = smooth(ring_inner - r) * smooth(r - hex_r);
            // Blade separation lines (thin) to suggest individual blades.
            let line_ang = (ang + 0.35).rem_euclid(sector);
            let line = smooth(1.2 - (line_ang * r).abs()) * blade_zone;
            let blade_col = [0xDD as f32, 0xE6 as f32, 0xFF as f32];
            for i in 0..3 {
                col[i] = lerp(col[i], 255.0, ring);
                col[i] = lerp(col[i], blade_col[i], blade_zone * 0.92);
                col[i] = lerp(col[i], 0x8A as f32, line * 0.5);
            }
            let idx = ((y * size + x) * 4) as usize;
            out[idx] = col[0] as u8;
            out[idx + 1] = col[1] as u8;
            out[idx + 2] = col[2] as u8;
            out[idx + 3] = (mask * 255.0) as u8;
        }
    }
    out
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t.clamp(0.0, 1.0)
}

fn smooth(d: f32) -> f32 {
    (d + 0.5).clamp(0.0, 1.0)
}
