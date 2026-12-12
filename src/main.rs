//! Renders a rotating, shaded torus as coloured ASCII art in the terminal or the browser.
#![forbid(unsafe_code)]

mod scene;
#[cfg(not(target_arch = "wasm32"))]
mod terminal;
#[cfg(target_arch = "wasm32")]
mod web;

/// Runs the animation in the terminal.
///
/// # Errors
///
/// Returns an error if the terminal cannot be configured, read or written.
#[cfg(not(target_arch = "wasm32"))]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    terminal::run()
}

/// Does nothing; the script in `index.html` drives the animation through [`web::render`].
#[cfg(target_arch = "wasm32")]
fn main() {}
