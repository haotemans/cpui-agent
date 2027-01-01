#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::env;
use std::path::PathBuf;

use cpui::{BaseColor, Options, Theme};
use cpui_agent_app::{AppLaunchConfig, CpuiAgentApp, brand};

fn main() -> Result<(), cpui::Error> {
    let mut config = AppLaunchConfig::default_desktop();

    let mut args = env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--data-dir" => {
                if let Some(dir) = args.next() {
                    config.data_dir = PathBuf::from(dir);
                }
            }
            "--demo" => {
                config.auto_run_demo = true;
            }
            _ => {}
        }
    }

    // The workspace supplies the language and appearance for the first frame.
    let app = CpuiAgentApp::new(config);
    cpui::run(window_options(&app), app)
}

fn window_options(app: &CpuiAgentApp) -> Options {
    let light = Theme::light().with_base_color(BaseColor::Slate);
    let dark = Theme::dark().with_base_color(BaseColor::Slate);

    Options::new(brand::title())
        .app_id("io.github.haotemans.Yi")
        .icon(brand::icon().clone())
        .appearance(app.appearance)
        // Keep the OS title and icon for task switching, but draw the name only on hover.
        .decorations(cfg!(target_os = "macos"))
        .integrated_title_bar(cfg!(target_os = "macos"))
        .size(1280, 820)
        .min_size(860, 580)
        .centered()
        .themes(light, dark)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use cpui::Appearance;
    use cpui_agent_persistence::{JsonFileStore, UiLanguage};

    use super::*;

    #[test]
    fn native_window_uses_saved_appearance_and_language_at_launch() {
        let dir = tempfile::tempdir().unwrap();
        let store = JsonFileStore::new(dir.path().join("workspace.json"));
        let open = || {
            let app = CpuiAgentApp::new(AppLaunchConfig {
                data_dir: dir.path().to_owned(),
                step_delay: Duration::ZERO,
                auto_run_demo: false,
            });
            window_options(&app)
        };

        let initial = open();
        assert_eq!(initial.title, "易");
        assert_eq!(initial.decorations, cfg!(target_os = "macos"));
        assert_eq!(initial.integrated_title_bar, cfg!(target_os = "macos"));
        assert_eq!(initial.appearance, Appearance::System);
        assert_eq!(initial.icon.as_ref(), Some(brand::icon()));

        let mut workspace = store.load().unwrap();
        workspace.settings.language = UiLanguage::English;
        workspace.settings.appearance = "dark".into();
        store.save(&workspace).unwrap();
        let restored = open();
        assert_eq!(restored.title, "Yi");
        assert_eq!(restored.appearance, Appearance::Dark);
        assert_eq!(restored.icon, initial.icon);
    }
}
