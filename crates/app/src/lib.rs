mod color;
mod commands;
mod composite;
mod connect;
mod cursor;
mod editor;
mod finder;
mod frames;
mod gpu;
mod home;
mod jobs;
mod layout;
mod lift;
mod menus;
mod messages;
mod opened;
mod pen;
mod picker;
mod places;
mod planes;
mod preview;
mod region;
pub mod report;
mod settings;
mod sparkle;
mod start;
mod stats;
mod sync;
mod telemetry;
mod theme;
mod trial;
mod updater;
pub mod updates;
mod view;
mod welcome;
mod widgets;
#[cfg(any(windows, test))]
mod windows_graphics;

pub use home::run;
pub use telemetry::share_trial_while_serving;

pub fn agent_roots() -> Vec<std::path::PathBuf> {
    settings::default_path()
        .as_deref()
        .map(settings::Settings::load)
        .unwrap_or_default()
        .agent_roots()
}

pub const VERSION: &str = match env!("KLAD_BUILD").is_empty() {
    true => env!("CARGO_PKG_VERSION"),
    false => concat!(env!("CARGO_PKG_VERSION"), " (", env!("KLAD_BUILD"), ")"),
};

fn background() -> &'static rayon::ThreadPool {
    static POOL: std::sync::OnceLock<rayon::ThreadPool> = std::sync::OnceLock::new();
    POOL.get_or_init(|| {
        let cores = std::thread::available_parallelism().map_or(2, |n| n.get());
        rayon::ThreadPoolBuilder::new()
            .num_threads(cores.saturating_sub(1).max(1))
            .thread_name(|i| format!("draw background {i}"))
            .build()
            .expect("a background thread pool")
    })
}
