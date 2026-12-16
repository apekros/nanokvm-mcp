//! Async Sipeed NanoKVM client (firmware 2.3+).
mod auth;
mod client;
mod error;
mod hid;
mod image;
mod ws;

pub use client::{Config, Layout, MouseButton, NanoKvmClient};
pub use error::{Error, Result};
pub use image::process_image;
