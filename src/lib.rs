//! DoorMoji Studio: the companion app of the DoorMoji door display.
//!
//! The protocol, the media conversion, the link and the interface (egui) are plain Rust and build on each system,
//! so the tests and the desktop test bench run on the development computer. `android` holds the platform part.

pub mod effects;
pub mod emotes;
pub mod link;
pub mod media;
pub mod proto;
pub mod scene;
pub mod sequence;
pub mod ui;

#[cfg(target_os = "android")]
mod android;
