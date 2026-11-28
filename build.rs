//! Build script: embeds the application icon and version information into the
//! Windows executable. Does nothing on other platforms.

include!("src/icon_gen.rs");

fn main() {
    println!("cargo:rerun-if-changed=src/icon_gen.rs");
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    let ico = out.join("checkshot.ico");
    std::fs::write(&ico, build_ico(&[16, 24, 32, 48, 64, 128, 256])).expect("write icon");

    let mut res = winresource::WindowsResource::new();
    res.set_icon(ico.to_str().expect("utf-8 path"));
    res.set(
        "FileDescription",
        "Checkshot - Kiểm tra số lần chụp máy ảnh",
    );
    res.set("ProductName", "Checkshot");
    res.set("OriginalFilename", "checkshot.exe");
    res.set_language(0x042a); // Vietnamese
    if let Err(e) = res.compile() {
        // A missing resource compiler must not break the build.
        println!("cargo:warning=Không nhúng được icon Windows: {e}");
    }
}

/// Minimal .ico writer using 32-bit BMP entries.
fn build_ico(sizes: &[u32]) -> Vec<u8> {
    let mut images: Vec<Vec<u8>> = Vec::new();
    for &s in sizes {
        let rgba = rgba(s);
        let mut bmp = Vec::new();
        // BITMAPINFOHEADER (height doubled: XOR bitmap + AND mask)
        bmp.extend_from_slice(&40u32.to_le_bytes());
        bmp.extend_from_slice(&(s as i32).to_le_bytes());
        bmp.extend_from_slice(&((s * 2) as i32).to_le_bytes());
        bmp.extend_from_slice(&1u16.to_le_bytes());
        bmp.extend_from_slice(&32u16.to_le_bytes());
        bmp.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
        let mask_row = s.div_ceil(32) * 4;
        let size_image = s * s * 4 + mask_row * s;
        bmp.extend_from_slice(&size_image.to_le_bytes());
        bmp.extend_from_slice(&[0u8; 16]);
        // Pixels bottom-up, BGRA.
        for y in (0..s).rev() {
            for x in 0..s {
                let i = ((y * s + x) * 4) as usize;
                bmp.extend_from_slice(&[rgba[i + 2], rgba[i + 1], rgba[i], rgba[i + 3]]);
            }
        }
        bmp.extend(std::iter::repeat_n(0u8, (mask_row * s) as usize));
        images.push(bmp);
    }
    let mut ico = Vec::new();
    ico.extend_from_slice(&0u16.to_le_bytes());
    ico.extend_from_slice(&1u16.to_le_bytes());
    ico.extend_from_slice(&(images.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * images.len() as u32;
    for (img, &s) in images.iter().zip(sizes) {
        let dim = if s >= 256 { 0u8 } else { s as u8 };
        ico.extend_from_slice(&[dim, dim, 0, 0]);
        ico.extend_from_slice(&1u16.to_le_bytes());
        ico.extend_from_slice(&32u16.to_le_bytes());
        ico.extend_from_slice(&(img.len() as u32).to_le_bytes());
        ico.extend_from_slice(&offset.to_le_bytes());
        offset += img.len() as u32;
    }
    for img in images {
        ico.extend_from_slice(&img);
    }
    ico
}
