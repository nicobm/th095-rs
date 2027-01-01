//! Pure safe Rust 2024 Wayland/Vulkan translation of
//! 東方文花帖　～ Shoot the Bullet.
//!
//! Translated from the N0zoM1z0/th095 C++ reconstruction following the
//! architecture of th06-rs / th07-rs / th08-rs / th09-rs / th10-rs:
//! Linux-only, Wayland-only, Vulkan wgpu renderer, pure-Rust oxisound-pulse
//! audio, direct launch and rootless `~/.local` installation.

#![forbid(unsafe_code)]

/// Canonical visible game title: kanji title, U+3000 full-width space,
/// U+FF5E fullwidth tilde, ASCII space and official English subtitle.
pub const GAME_TITLE: &str = "東方文花帖　～ Shoot the Bullet.";

pub mod app;
pub mod audio;
pub mod core;
pub mod crashlog;
pub mod formats;
#[cfg(feature = "platform")]
pub mod icon;
pub mod installer;
pub mod joystick;
pub mod out;
pub mod pacer;
pub mod platform;
pub mod render;
pub mod settings;
pub mod sources;
pub mod startup;
pub mod version;

#[cfg(all(feature = "platform", not(feature = "vulkan")))]
compile_error!("the `platform` feature requires the `vulkan` feature");
