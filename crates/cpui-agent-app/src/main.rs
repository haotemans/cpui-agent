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

    let light = Theme::light().with_base_color(BaseColor::Slate);
    let dark = Theme::dark().with_base_color(BaseColor::Slate);

    // Load the workspace language before constructing the native title.
    let app = CpuiAgentApp::new(config);
    let options = Options::new(brand::title())
        .app_id("io.github.haotemans.StackSail")
        .icon(brand::icon().clone())
        .size(1280, 820)
        .min_size(860, 580)
        .centered()
        .themes(light, dark);

    cpui::run(options, app)
}
