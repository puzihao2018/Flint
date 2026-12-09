//! Flint's engine, independent of any front end.
//!
//! This crate must not depend on Tauri, a webview, or UI resources. The desktop
//! app, the headless binaries and future CLI/socket front ends all drive it
//! through the same public API.
#[macro_use]
pub mod message;
pub mod api;
pub mod engine;
pub mod host;
pub mod manifest;
