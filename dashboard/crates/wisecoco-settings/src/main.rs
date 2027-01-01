mod app;
mod login_item;
mod pages;
mod thumbnails;

use std::path::PathBuf;

use anyhow::{Context, Result};
use gpui_kit::component::{Theme, TitleBar};
use gpui_kit::{
    App, AppContext, Bounds, KeyBinding, TaskExt, WindowBounds, WindowOptions, actions, px, size,
};
use wisecoco_config::default_config_path;

use crate::app::SettingsApp;

actions!(
    wisecoco_settings,
    [Quit, CloseWindow, SaveNow, ReloadConfig]
);

fn parse_config_arg() -> Result<Option<PathBuf>> {
    let mut config_path = default_config_path();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--config" => {
                let raw = args.next().context("missing --config value")?;
                config_path = PathBuf::from(raw);
            }
            "-V" | "--version" => {
                println!("wisecoco-settings {}", env!("WISECOCO_GIT_VERSION"));
                return Ok(None);
            }
            "-h" | "--help" => {
                println!(
                    "wisecoco-settings [options]\n\
                     \n\
                     Options:\n\
                     \x20 --config <path>   YAML config path (default: ~/.config/wisecoco14/dashboard.yaml)\n\
                     \x20 -V, --version     Show version information\n\
                     \x20 -h, --help        Show this help message"
                );
                return Ok(None);
            }
            other => anyhow::bail!("unknown argument: {other}"),
        }
    }
    Ok(Some(config_path))
}

fn main() -> Result<()> {
    let Some(config_path) = parse_config_arg()? else {
        return Ok(());
    };

    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx: &mut App| {
            gpui_kit::init(cx);
            cx.bind_keys([
                KeyBinding::new("cmd-q", Quit, None),
                KeyBinding::new("cmd-w", CloseWindow, None),
                KeyBinding::new("cmd-s", SaveNow, None),
                KeyBinding::new("cmd-r", ReloadConfig, None),
            ]);
            cx.on_action(|_: &Quit, cx| cx.quit());
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();

            let bounds = Bounds::centered(None, size(px(1100.0), px(760.0)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(900.0), px(620.0))),
                ..TitleBar::window_options()
            };

            let cfg_path = config_path.clone();
            gpui_kit::open_window(options, cx, move |window, cx| {
                Theme::sync_system_appearance(Some(window), cx);
                window.set_window_title("WisecocoBar 설정");
                window
                    .observe_window_appearance(|window, cx| {
                        Theme::sync_system_appearance(Some(window), cx);
                    })
                    .detach();
                cx.new(|cx| SettingsApp::new(cfg_path, window, cx))
            })
            .detach_and_log_err(cx);

            cx.activate(true);
        });

    Ok(())
}
