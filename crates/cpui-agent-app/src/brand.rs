//! Desktop identity shared by the window and the CPUI workspace.

use std::sync::OnceLock;

use cpui::{Bitmap, t};

pub fn title() -> String {
    t!("app-title").to_string()
}

pub fn icon() -> &'static Bitmap {
    static ICON: OnceLock<Bitmap> = OnceLock::new();
    ICON.get_or_init(|| {
        Bitmap::from_png(include_bytes!("../assets/icon.png")).expect("valid StackSail icon")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_icons_cover_common_dpi_sizes_and_match_the_desktop() {
        let ico = include_bytes!("../assets/icon.ico");
        let sizes = [16_u32, 20, 24, 32, 40, 48, 64, 96, 128, 256];
        assert_eq!(&ico[..4], &[0, 0, 1, 0]);
        assert_eq!(u16::from_le_bytes([ico[4], ico[5]]) as usize, sizes.len());
        for (entry, size) in ico[6..].chunks_exact(16).zip(sizes) {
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
