//! Core engine for AppImage Appstore.
//!
//! This crate has no UI dependency. The egui front-end, the CLI, and tests all
//! call [`service::AppService`] and exchange JSON-serialisable model types.

pub mod config;
pub mod error;
pub mod http;
pub mod logger;
pub mod metadata;
pub mod model;
pub mod paths;
pub mod platform;
pub mod service;
pub mod store;
pub mod update;

pub use config::Config;
pub use error::{AppError, Result};
pub use paths::AppPaths;
pub use service::{AppService, CatalogSnapshot};
