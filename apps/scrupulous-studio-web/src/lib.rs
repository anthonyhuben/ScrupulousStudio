//! Scrupulous Web: WebAssembly and WebGL browser build for Scrupulous.
#![forbid(unsafe_code)]

#[cfg(target_arch = "wasm32")]
mod web;

#[cfg(target_arch = "wasm32")]
pub use web::*;
