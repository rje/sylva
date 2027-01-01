//! How long things take. A web page has no such clock, and asking for one there stops the program, so there everything takes no time.
#[cfg(not(target_family = "wasm"))]
pub use std::time::Instant;

#[cfg(target_family = "wasm")]
#[derive(Clone, Copy)]
pub struct Instant;

#[cfg(target_family = "wasm")]
impl Instant {
    pub fn now() -> Self {
        Self
    }

    pub fn elapsed(&self) -> std::time::Duration {
        std::time::Duration::ZERO
    }
}
