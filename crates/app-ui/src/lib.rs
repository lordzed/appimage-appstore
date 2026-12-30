//! egui interface for AppImage Appstore.
//!
//! The UI is split into hand-painted components ([`components`]), a palette
//! and style layer ([`theme`]), transient state ([`state`]), an asynchronous
//! image cache ([`images`]), screen-level views ([`views`]), and the eframe
//! application controller ([`app`]).

pub mod app;
pub mod components;
pub mod images;
pub mod state;
pub mod theme;
pub mod util;
pub mod views;

pub use app::{run, AppStoreApp, LaunchOptions};
pub use state::Tab;
