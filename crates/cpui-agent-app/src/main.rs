#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::env;
use std::path::PathBuf;

use cpui::{BaseColor, Options, Theme};
use cpui_agent_app::{AppLaunchConfig, CpuiAgentApp, brand};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let app = launch(env::args().skip(1))?;
    cpui::run(window_options(&app), app)?;
    Ok(())
}

fn launch(
    mut args: impl Iterator<Item = String>,
) -> Result<CpuiAgentApp, Box<dyn std::error::Error>> {
    let mut config = AppLaunchConfig::default_desktop();

    let mut directory = None;
    let mut demo_chats = false;
    let mut terminal = false;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--data-dir" => {
                if let Some(dir) = args.next() {
                    directory = Some(PathBuf::from(dir));
                }
            }
            "--demo-chats" => demo_chats = true,
            "--terminal" => terminal = true,
            "--demo" => {
                config.auto_run_demo = true;
            }
            _ => {}
        }
    }

    if demo_chats {
        let Some(directory) = directory.filter(|_| !config.auto_run_demo) else {
            return Err(
                "Use --demo-chats with --data-dir <new directory> and without --demo.".into(),
            );
        };
        // Create exclusively, before opening any workspace. Never reset a previous preview.
        let path = std::path::absolute(directory)?;
        std::fs::create_dir(&path)?;
        config.data_dir = path;
    } else if let Some(path) = directory {
        config.data_dir = path;
    }

    let mut app = CpuiAgentApp::new(config);
    if demo_chats {
        app.launch_demo_chats()?;
    }
    app.dock.open = terminal;
    Ok(app)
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
    fn terminal_flag_only_opens_the_panel() {
        let dir = tempfile::tempdir().unwrap();
        let args = ["--data-dir".to_string(), dir.path().display().to_string()];
        assert!(!launch(args.clone().into_iter()).unwrap().dock.open);
        let app = launch(args.into_iter().chain(["--terminal".to_string()])).unwrap();
        assert!(app.dock.open);
        assert!(app.dock.group.tabs.is_empty() && app.tasks.is_empty());
    }

    #[test]
    fn conversation_preview_never_resets_an_existing_workspace() {
        let dir = tempfile::tempdir().unwrap();
        let saved = dir.path().join("workspace.json");
        std::fs::write(&saved, "keep").unwrap();
        assert!(launch(["--demo-chats".to_string()].into_iter()).is_err());
        assert!(
            launch(
                [
                    "--demo-chats".to_string(),
                    "--data-dir".into(),
                    dir.path().display().to_string()
                ]
                .into_iter()
            )
            .is_err()
        );
        assert_eq!(std::fs::read_to_string(saved).unwrap(), "keep");
    }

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
