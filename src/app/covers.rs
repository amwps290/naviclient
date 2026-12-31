//! Cover loading, palettes, texture retention and artwork rendering.

pub(crate) mod artwork;
pub(in crate::app) mod default_image;
pub(in crate::app) mod loading;
pub(in crate::app) mod state;
pub(in crate::app) mod texture_state;
pub(in crate::app) mod textures;
pub(in crate::app) mod thumbnails;
pub(in crate::app) mod turntable;
pub(in crate::app) mod view;

#[cfg(test)]
mod memory_tests;
