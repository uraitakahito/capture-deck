//! capture-deck の画面（egui）。WebAssembly にして、server が配る。
mod app;
mod glow;
pub mod text;
pub mod theme;
mod views;
#[cfg(target_arch = "wasm32")]
mod web;

pub use app::{Answer, App, Ask, Effect, Refusal, Trouble};
pub use text::Lang;
