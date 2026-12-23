//! Cacharrito: the Rune UI shell.
//!
//! The window is a Rune `AppSpec`; `ui::app` owns the terminal session, the row-buffered
//! screen and the input path, while `ui::terminal` paints it. Core and config stay
//! Rune-free (docs/ARCHITECTURE.md §2).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![forbid(unsafe_code)]

mod cli;
// The catalog ships more chrome strings than this round renders yet.
#[allow(dead_code)]
mod i18n;
mod ui;

use rune::AppSpec;

fn main() {
    if rune_updater::entry("cacharrito", env!("CARGO_PKG_VERSION")) {
        return;
    }
    match cli::parse(rune::extra_args()) {
        Ok(parsed) => cli::install(parsed),
        Err(error) => {
            eprintln!("cacharrito: {error}");
            std::process::exit(2);
        }
    }
    // Begin discovering the system fonts on Rune's background font worker while the window
    // and GPU are created. A live window loads the system monospace family asynchronously and
    // silently falls back to sans (Inter) until it registers, which would give the first
    // terminal measurement a cell width nearly half as wide again. Headless tooling keeps its
    // synchronous, deterministic font path.
    if !rune::tooling::is_headless() {
        rune::text::prewarm_system_fonts();
    }
    rune::set_app_id("io.github.javicordero.Cacharrito");
    if let Err(error) = rune::set_app_icon(
        include_bytes!("../../../assets/icons/256x256/io.github.javicordero.Cacharrito.png")
            .as_slice(),
    ) {
        eprintln!("cacharrito: cannot set window icon: {error}");
    }
    let spec = AppSpec {
        scenes: ui::scenes::SCENES,
        setup: Some(ui::app::setup),
        poll: Some(ui::app::poll),
        on_key: Some(ui::app::on_key),
        ..AppSpec::new("Cacharrito", (960.0, 600.0), ui::app::init, ui::app::view)
    };

    launch(spec);
}

/// Runs the app, giving headless debug builds on Windows a bigger stack.
fn launch(spec: AppSpec<ui::app::Cacharrito>) {
    // Rune's headless tooling renders on the calling thread and overflows the default 1 MiB
    // PE stack during the first GPU frame in debug builds (docs/BUILD.md, reproduced here).
    // The documented linker flag lives in .cargo/config.toml, outside this crate, so headless
    // runs get an explicitly sized thread instead. Windowed runs stay on the main thread:
    // winit refuses to create its event loop elsewhere on Windows.
    #[cfg(all(windows, debug_assertions))]
    if rune::tooling::is_headless() {
        std::thread::Builder::new()
            .name(String::from("cacharrito-headless"))
            .stack_size(64 * 1024 * 1024)
            .spawn(move || rune::run(spec))
            .expect("spawn the headless thread")
            .join()
            .expect("the headless thread panicked");
        return;
    }
    rune_updater::attach!(rune::App::new(spec)).run();
}
