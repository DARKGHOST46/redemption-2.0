#![forbid(unsafe_code)]
//! Pure, OS-independent core primitives for Redemption 2.0:
//! G2-continuous squircle geometry, color palettes, config, atomic storage, i18n,
//! shared models, and the versioned typed message bus (`bus`).

pub mod bus;
pub mod color;
pub mod config;
pub mod i18n;
pub mod models;
pub mod squircle;
pub mod store;
