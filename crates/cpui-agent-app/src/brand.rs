//! Desktop identity shared by the window and the CPUI workspace.

use std::sync::OnceLock;

use cpui::{Bitmap, t};

pub fn title() -> String {
    t!("app-title").to_string()
}

pub fn icon() -> &'static Bitmap {
    static ICON: OnceLock<Bitmap> = OnceLock::new();
    ICON.get_or_init(|| {
        Bitmap::from_png(include_bytes!("../assets/icon.png")).expect("valid Yi icon")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bagua_keeps_the_earlier_heaven_order() {
        // Clockwise from the top: 乾, 巽, 坎, 艮, 坤, 震, 离, 兑.
        // Read the actual rendered lines from the outside towards the centre.
        let signs = [0b111, 0b110, 0b010, 0b100, 0b000, 0b001, 0b101, 0b011];
        let bitmap = icon();
        assert_eq!(bitmap.size(), (256, 256));
        for (i, sign) in signs.into_iter().enumerate() {
            let (sin, cos) = (i as f64 * std::f64::consts::FRAC_PI_4).sin_cos();
            let mut pattern = 0;
            for radius in [101.0, 85.0, 69.0] {
                let stroke = |offset: f64| {
                    let x = (128.0 + radius * sin + offset * cos) as usize;
                    let y = (128.0 - radius * cos + offset * sin) as usize;
                    bitmap.rgba()[4 * (y * 256 + x) + 1] > 200
                };
                assert!(stroke(-13.0) && stroke(13.0));
                pattern = (pattern << 1) | i32::from(stroke(0.0));
            }
            assert_eq!(pattern, sign, "trigram {i}");
        }
    }

    #[test]
    fn windows_icons_cover_common_dpi_sizes_and_match_the_desktop() {
        let ico = include_bytes!("../assets/icon.ico");
        let sizes = [16_u32, 20, 24, 32, 40, 48, 64, 96, 128, 256];
        assert_eq!(&ico[..4], &[0, 0, 1, 0]);
        assert_eq!(u16::from_le_bytes([ico[4], ico[5]]) as usize, sizes.len());
        let directory = &ico[6..6 + 16 * sizes.len()];
        for (entry, size) in directory.as_chunks::<16>().0.iter().zip(sizes) {
            // In an ICO directory a zero dimension denotes 256 pixels.
            assert_eq!(&entry[..2], &[size as u8; 2]);
            assert_eq!(u16::from_le_bytes([entry[6], entry[7]]), 32);
            let len = u32::from_le_bytes(entry[8..12].try_into().unwrap()) as usize;
            let offset = u32::from_le_bytes(entry[12..16].try_into().unwrap()) as usize;
            let image = Bitmap::from_png(&ico[offset..offset + len]).unwrap();
            assert_eq!(image.size(), (size, size));
            assert!(image.rgba()[3] < 32, "expected a transparent corner");
            if size == 256 {
                assert!(icon() == &image);
            }
        }
    }
}
