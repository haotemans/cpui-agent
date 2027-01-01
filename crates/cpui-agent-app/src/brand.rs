//! Desktop identity shared by the window and the CPUI workspace.

use std::sync::OnceLock;

use cpui::i18n::Message;
use cpui::{Bitmap, t};
use cpui_agent_orchestrator::TaskStatus;

pub fn title() -> String {
    t!("app-title").to_string()
}

pub fn icon() -> &'static Bitmap {
    static ICON: OnceLock<Bitmap> = OnceLock::new();
    ICON.get_or_init(|| {
        Bitmap::from_png(include_bytes!("../assets/icon.png")).expect("valid Yi icon")
    })
}

/// Keep the desktop mark upright. In a conversation each active agent brings
/// its stroke to the right, with the same center and no idle animation.
pub(crate) fn toolbar_icon(status: Option<&TaskStatus>) -> (&'static Bitmap, Message<'static>) {
    static WORKER: OnceLock<Bitmap> = OnceLock::new();
    static REVIEWER: OnceLock<Bitmap> = OnceLock::new();
    match status {
        Some(TaskStatus::WorkerRunning { .. }) => {
            (WORKER.get_or_init(|| quarter_turn(true)), t!("mark-worker"))
        }
        Some(TaskStatus::ReviewerRunning { .. }) => (
            REVIEWER.get_or_init(|| quarter_turn(false)),
            t!("mark-reviewer"),
        ),
        _ => (icon(), t!("mark-rest")),
    }
}

// Rotate whole pixels so the diagonal gap stays sharp. Cache both directions.
fn quarter_turn(clockwise: bool) -> Bitmap {
    let original = icon();
    let (w, h) = original.size();
    let pixels = original.rgba().as_chunks::<4>().0;
    let mut rotated = Vec::with_capacity(original.rgba().len());
    for y in 0..w {
        for x in 0..h {
            let index = if clockwise {
                (h - 1 - x) * w + y
            } else {
                x * w + (w - 1 - y)
            };
            rotated.extend_from_slice(&pixels[index as usize]);
        }
    }
    Bitmap::from_rgba(h, w, rotated).expect("rotation preserves pixel count")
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
            // The two strokes share a center. Allow for rounding at antialiased edges.
            let pixels = image.rgba().as_chunks::<4>().0;
            assert!(
                pixels
                    .iter()
                    .zip(pixels.iter().rev())
                    .all(|(a, b)| a[3].abs_diff(b[3]) <= 12),
                "asymmetric silhouette at {size} px"
            );
            let sample = |y: u32| pixels[((y * size / 256) * size + size / 2) as usize];
            assert!(sample(128)[3] < 64, "diagonal gap filled at {size} px");
            let (teal, blue) = (sample(76), sample(180));
            assert!(teal[3] > 220 && blue[3] > 220);
            assert!(teal[1] > blue[1] && teal[2] < blue[2]);
            if size == 256 {
                assert!(icon() == &image);
            }
        }
    }

    #[test]
    fn handoff_rotates_the_same_two_strokes_around_one_center() {
        let (worker, _) = toolbar_icon(Some(&TaskStatus::WorkerRunning { attempt: 1 }));
        let (reviewer, _) = toolbar_icon(Some(&TaskStatus::ReviewerRunning { attempt: 1 }));
        assert_ne!(worker, icon());
        assert_ne!(worker, reviewer);
        // The worker brings the teal stroke to the right, the reviewer the blue stroke.
        let right = 128 * 256 + 180;
        let green_on_right = |mark: &Bitmap| mark.rgba()[right * 4 + 1];
        assert!(green_on_right(worker) > green_on_right(reviewer));
        assert!(
            worker.rgba().as_chunks::<4>().0.iter().rev().eq(reviewer
                .rgba()
                .as_chunks::<4>()
                .0
                .iter())
        );
        for status in [
            None,
            Some(&TaskStatus::AwaitingApproval),
            Some(&TaskStatus::Cancelled),
        ] {
            assert!(std::ptr::eq(toolbar_icon(status).0, icon()));
        }
    }
}
