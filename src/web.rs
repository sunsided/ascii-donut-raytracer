//! Browser front end: renders frames as HTML for the script in `index.html`.

use std::fmt::Write;

use wasm_bindgen::prelude::wasm_bindgen;

use crate::scene::Scene;

/// Renders the frame at `seconds` as `height` lines of `width` characters, for use in a `<pre>`.
///
/// Runs of equal colour share one `<span>`. No glyph needs HTML escaping.
#[wasm_bindgen]
pub fn render(seconds: f32, width: u16, height: u16) -> String {
    let scene = Scene::at(seconds);
    let mut html = String::new();

    for j in 0..height {
        let mut current_color = None;

        for i in 0..width {
            let cell = scene.cell(i, j, (width, height));
            let color = cell.map(|(_, color)| color);

            if color != current_color {
                if current_color.is_some() {
                    html.push_str("</span>");
                }

                if let Some((r, g, b)) = color {
                    let _ = write!(html, "<span style=color:#{r:02x}{g:02x}{b:02x}>");
                }

                current_color = color;
            }

            html.push(cell.map_or(' ', |(glyph, _)| glyph));
        }

        if current_color.is_some() {
            html.push_str("</span>");
        }

        html.push('\n');
    }

    html
}
