//! Terminal front end: draws the scene with ANSI colours until a key is pressed.

use std::error::Error;
use std::io::{self, BufWriter, Write, stdout};
use std::time::{Duration, Instant};

use crossterm::{
    cursor::{Hide, MoveTo, Show},
    event, execute, queue,
    style::{Color, ResetColor, SetForegroundColor},
    terminal::{
        Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode,
        enable_raw_mode, size as term_size,
    },
};

use crate::scene::Scene;

/// Queues one full frame of `size` (columns, rows) characters.
fn draw_frame(out: &mut impl Write, scene: &Scene, size: (u16, u16)) -> io::Result<()> {
    let (width, height) = size;
    let mut current_color = None;

    for j in 0..height {
        queue!(out, MoveTo(0, j))?; // Move to start of each line

        for i in 0..width {
            let Some((glyph, color)) = scene.cell(i, j, size) else {
                write!(out, " ")?;
                continue;
            };

            // Only change color when it's different from current
            if current_color != Some(color) {
                queue!(out, SetForegroundColor(Color::from(color)))?;
                current_color = Some(color);
            }

            write!(out, "{glyph}")?;
        }
    }

    queue!(out, ResetColor)
}

/// Restores the terminal when dropped, so that errors and early exits are covered too.
struct TerminalGuard;

impl Drop for TerminalGuard {
    /// Undoes the setup in [`run`]; errors are ignored because nothing can be done about them.
    fn drop(&mut self) {
        let _ = execute!(stdout(), ResetColor, Show, LeaveAlternateScreen);
        let _ = disable_raw_mode();
    }
}

/// Animates the torus until a key is pressed or all frames are drawn.
///
/// # Errors
///
/// Returns an error if the terminal cannot be configured, read or written.
pub fn run() -> Result<(), Box<dyn Error>> {
    let moving = 20_000; // frames

    // terminal setup; `out` is declared after the guard so it is flushed before the restore
    enable_raw_mode()?;
    let _guard = TerminalGuard;
    let mut out = BufWriter::with_capacity(1 << 17, stdout());
    execute!(out, EnterAlternateScreen, Hide)?;

    let start = Instant::now();
    let mut size = (0, 0);

    for _ in 0..moving {
        let new_size = term_size()?;
        if new_size != size {
            queue!(out, Clear(ClearType::All))?;
            size = new_size;
        }

        draw_frame(&mut out, &Scene::at(start.elapsed().as_secs_f32()), size)?;
        out.flush()?;

        // small delay so it’s visible; any key press (including Ctrl-C) quits
        if event::poll(Duration::from_millis(16))? && event::read()?.is_key_press() {
            break;
        }
    }

    Ok(())
}
