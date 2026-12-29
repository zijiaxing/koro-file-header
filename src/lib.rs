//! OpenIDEA port of the koroFileHeader extension.
//!
//! The pure template/parsing logic lives in the sibling modules and takes its
//! configuration and runtime context explicitly; [`plugin`] contains the small
//! host-facing layer that subscribes to events and runs the contributed
//! commands.

#![recursion_limit = "512"]

pub mod config;
pub mod datetime;
pub mod language;
pub mod logic;
pub mod params;
pub mod plugin;
pub mod render;
pub mod textutil;

pub use plugin::KoroPlugin;

openidea_plugin::register_plugin!(KoroPlugin);
