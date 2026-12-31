//! capture-deck の画面（egui）。WebAssembly にして、server が配る。
mod app;
mod glow;
pub mod text;
pub mod theme;
mod views;
#[cfg(target_arch = "wasm32")]
mod web;

pub use app::{
    Answer, App, Ask, Bitmap, CHECK_DELAY, CRAWLS_PACE_BUSY, CRAWLS_PACE_IDLE, Calendar, Effect,
    FIDELITY_PACE, FIDELITY_TRIES, LINKS_PACE, ROWS_PAGE, Refusal, Topic, Trouble, Unopened,
};
pub use text::Lang;
