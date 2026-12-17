//! Shared native renderer and input model for the taskbar and details popup.
pub mod brand;
pub mod bridge;
pub mod glyph;
pub mod ink;
pub mod input;
pub mod model;
pub mod motion;
pub mod surface;

#[cfg(test)]
mod checks;
