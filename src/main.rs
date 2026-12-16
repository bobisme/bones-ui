//! bones-ui: a desktop GUI for the bones issue tracker.
//!
//! Usage: `bones-ui [PROJECT_DIR] [--light|--dark] [--done] [--select ID] [--query TEXT]`. The project is the nearest
//! ancestor of PROJECT_DIR holding `.bones/`. Without PROJECT_DIR it is found
//! from the current directory, else the most recently opened project is used,
//! else a welcome screen offers to open a folder.

mod actions;
mod app;
mod dialogs;
mod graph;
mod icons;
mod model;
mod search;
mod settings;
mod shell;
mod theme;
#[cfg(test)]
mod ui_tests;

use gpui_kit::*;
use std::path::PathBuf;

const USAGE: &str = "usage: bones-ui [PROJECT_DIR] [--light|--dark] [--done] [--select BONE_ID] [--query TEXT] [--no-semantic]";

fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_env("BONES_UI_LOG")
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn")),
        )
        .with_writer(std::io::stderr)
        .init();

    let mut dir = None;
    let mut start = app::StartOptions {
        open: std::env::var("BONES_UI_OPEN").ok(),
        ..Default::default()
    };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--light" => start.appearance = theme::Appearance::Light,
            "--dark" => start.appearance = theme::Appearance::Dark,
            "--done" => start.show_done = true,
            "--no-semantic" => start.no_semantic = true,
            "--select" => start.select = args.next(),
            "--query" => start.query = args.next(),
            "-h" | "--help" => {
                println!("{USAGE}");
                return;
            }
            other if other.starts_with('-') => {
                eprintln!("bones-ui: unknown option {other}\n{USAGE}");
                std::process::exit(2);
            }
            other => dir = Some(PathBuf::from(other)),
        }
    }
    let explicit = dir.is_some();
    let start_dir = dir
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from("."));
    let start_dir = start_dir.canonicalize().unwrap_or(start_dir);
    let settings = settings::Settings::load();
    let project_root = match model::find_project_root(&start_dir) {
        Some(root) => Some(root),
        None if explicit => {
            eprintln!(
                "bones-ui: no .bones/ directory found in {} or its parents (run `bn init`)",
                start_dir.display()
            );
            std::process::exit(1);
        }
        None => settings.recent_projects().into_iter().next(),
    };

    let agent = actions::resolve_agent();
    if let Err(e) = actions::validate_agent(&agent) {
        eprintln!("bones-ui: {e} (set BONES_AGENT)");
        std::process::exit(1);
    }
    application().with_assets(icons::AppAssets).run(move |cx| {
        init(cx);
        cx.set_global(settings);
        theme::set_zoom(settings::Settings::get(cx).zoom.unwrap_or(1.), cx);
        theme::apply(start.appearance, None, cx);
        app::bind_keys(cx);
        cx.on_window_closed(|cx, _| cx.quit()).detach();

        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                None,
                size(px(1440.), px(900.)),
                cx,
            ))),
            titlebar: Some(TitlebarOptions {
                title: Some("bones".into()),
                ..Default::default()
            }),
            app_id: Some("bones-ui".into()),
            ..Default::default()
        };
        open_window(options, cx, move |window, cx| {
            cx.new(|cx| shell::Shell::new(agent, project_root, start, window, cx))
        })
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
