//! Build the development icon from the same master as the desktop packages.
//! A small pixel-font badge keeps it independent of fonts on the build host.
use image::{
    ExtendedColorType, Rgba,
    codecs::ico::{IcoEncoder, IcoFrame},
    imageops::{FilterType, resize},
};
use std::{fs::File, io::Write, path::Path};

pub fn generate(out: &Path, target: &str) {
    let source = "assets/icons/icon.png";
    println!("cargo:rerun-if-changed={source}");
    let mut icon = image::open(source).expect("read desktop icon").into_rgba8();
    let side = icon.width();
    assert_eq!(side, icon.height());
    // 17 columns, with one blank column between each letter.
    let letters = [
        "####  ##### #   #",
        "#   # #     #   #",
        "#   # #     #   #",
        "#   # ####  #   #",
        "#   # #     #   #",
        "#   # #      # # ",
        "####  #####   #  ",
    ];
    let cell = side / 32;
    let width = 21 * cell;
    let height = 10 * cell;
    let left = side - width;
    let top = side - height;
    let radius = 2 * cell;
    for y in 0..height {
        for x in 0..width {
            let dx = x.abs_diff(x.clamp(radius, width - radius));
            let dy = y.abs_diff(y.clamp(radius, height - radius));
            if dx * dx + dy * dy > radius * radius {
                continue;
            }
            let row = (y + cell / 2) / cell;
            let col = x / cell;
            let ink = (2..9).contains(&row)
                && (2..19).contains(&col)
                && letters[(row - 2) as usize].as_bytes()[(col - 2) as usize] == b'#';
            let color = if ink {
                [18, 25, 32, 255]
            } else {
                [98, 242, 218, 255]
            };
            icon.put_pixel(left + x, top + y, Rgba(color));
        }
    }
    if target == "macos" {
        // A single 512px PNG representation (ic09) in an Apple icon container.
        assert_eq!(side, 512);
        let mut png = std::io::Cursor::new(Vec::new());
        icon.write_to(&mut png, image::ImageFormat::Png).unwrap();
        let png = png.into_inner();
        let len = png.len() as u32;
        let mut file = File::create(out.join("dev.icns")).unwrap();
        file.write_all(b"icns").unwrap();
        file.write_all(&(len + 16).to_be_bytes()).unwrap();
        file.write_all(b"ic09").unwrap();
        file.write_all(&(len + 8).to_be_bytes()).unwrap();
        file.write_all(&png).unwrap();
    } else if target == "windows" {
        let frames: Vec<_> = [16, 24, 32, 48, 64, 128, 256]
            .into_iter()
            .map(|n| {
                let pixels = resize(&icon, n, n, FilterType::Lanczos3);
                IcoFrame::as_png(&pixels, n, n, ExtendedColorType::Rgba8).unwrap()
            })
            .collect();
        IcoEncoder::new(File::create(out.join("app.ico")).unwrap())
            .encode_images(&frames)
            .unwrap();
    } else {
        icon.save(out.join("dev.png")).unwrap();
    }
}
