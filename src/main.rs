//! Renders a rotating, shaded torus as coloured ASCII art in the terminal.
#![forbid(unsafe_code)]

use std::f32::consts::PI;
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

/// Width-to-height ratio of a terminal character, which is not square.
const PIXEL_ASPECT: f32 = 11.0 / 24.0;

/// Characters from empty to brightest.
const GLYPHS: &[u8; 10] = b" .:-=+*#%@"; // Brighter character progression

/// Lowest brightness of a surface point; maps to the first visible entry of [`GLYPHS`].
const MIN_BRIGHTNESS: f32 = 1.0 / (GLYPHS.len() - 1) as f32;

/// Rotation speed of the torus axis, in degrees per second.
const DEGREES_PER_SECOND: f32 = 36.0;

/// Distance at which a ray counts as touching the surface.
const HIT_DISTANCE: f32 = 0.001;

/// Pair of scalars; for a torus, `x` is the main radius and `y` the tube radius.
#[derive(Copy, Clone, Debug, Default)]
struct Vec2 {
    /// First component.
    x: f32,
    /// Second component.
    y: f32,
}

impl Vec2 {
    /// Creates a vector from its components.
    fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

/// Point or direction in scene space: X points away from the default camera, Y right, Z down.
#[derive(Copy, Clone, Debug, Default)]
struct Vec3 {
    /// Depth component.
    x: f32,
    /// Horizontal component.
    y: f32,
    /// Vertical component.
    z: f32,
}

impl Vec3 {
    /// Creates a vector from its components.
    fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }
    /// Component-wise sum.
    fn add(self, o: Vec3) -> Self {
        Self::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }
    /// Component-wise difference.
    fn sub(self, o: Vec3) -> Self {
        Self::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }
    /// Scales every component by `s`.
    fn mul(self, s: f32) -> Self {
        Self::new(self.x * s, self.y * s, self.z * s)
    }
    /// Dot product.
    fn dot(self, o: Vec3) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }
    /// Euclidean length.
    fn len(self) -> f32 {
        self.dot(self).sqrt()
    }
    /// Unit vector in the same direction; the zero vector stays zero.
    fn norm(self) -> Self {
        let l = self.len();
        if l > 0.0 { self.mul(1.0 / l) } else { self }
    }
}

/// Rotates `v` around the X axis by `angle_rad` radians.
fn rot_z(v: Vec3, angle_rad: f32) -> Vec3 {
    let (s, c) = angle_rad.sin_cos();
    // rotate the Y–Z plane like original AZ quaternion-from-euler(z)
    // (their camera used X forward; we keep X as-is, rotate (y,z))
    Vec3::new(v.x, c * v.y - s * v.z, s * v.y + c * v.z)
}

/// Signed distance from `p` to the surface of torus `t` with unit axis `tdir`; negative inside.
fn sd_torus(p: Vec3, t: Vec2, tdir: Vec3) -> f32 {
    // project p onto plane orthogonal to tdir,
    // then pull it onto the major radius circle (length = t.x),
    // distance to that circle minus tube radius t.y
    let p_proj = p.sub(tdir.mul(p.dot(tdir)));
    let p_proj = p_proj.norm().mul(t.x);
    p_proj.sub(p).len() - t.y
}

/// Outward unit normal at surface point `p`, from central differences of [`sd_torus`].
fn torus_normal(p: Vec3, t: Vec2, tdir: Vec3) -> Vec3 {
    let eps = 0.005;
    let dx = sd_torus(Vec3::new(p.x + eps, p.y, p.z), t, tdir)
        - sd_torus(Vec3::new(p.x - eps, p.y, p.z), t, tdir);
    let dy = sd_torus(Vec3::new(p.x, p.y + eps, p.z), t, tdir)
        - sd_torus(Vec3::new(p.x, p.y - eps, p.z), t, tdir);
    let dz = sd_torus(Vec3::new(p.x, p.y, p.z + eps), t, tdir)
        - sd_torus(Vec3::new(p.x, p.y, p.z - eps), t, tdir);
    Vec3::new(dx, dy, dz).norm()
}

/// Follows the ray from `ro` along unit direction `rd` and returns where it first hits the torus.
fn march(ro: Vec3, rd: Vec3, torus: Vec2, tdir: Vec3) -> Option<Vec3> {
    // the torus is centred on the origin, so nothing lies beyond this
    let far = ro.len() + torus.x + torus.y;
    let mut k = 0.0_f32;

    while k < far {
        let p = ro.add(rd.mul(k));
        let d = sd_torus(p, torus, tdir);
        if d < HIT_DISTANCE {
            return Some(p);
        }

        k += d;
    }

    None
}

/// Linearly interpolates between two `u8` values, with `t` in `0.0..=1.0`.
fn lerp(a: u8, b: u8, t: f32) -> u8 {
    (a as f32 + (b as f32 - a as f32) * t).round() as u8
}

/// Maps a brightness in `0.0..=1.0` to a blue-to-orange temperature gradient.
fn color_for(brightness: f32) -> Color {
    /// Evenly spaced RGB gradient stops.
    const GRADIENT: [(u8, u8, u8); 6] = [
        (0, 0, 150),     // Deep blue
        (50, 100, 255),  // Medium blue
        (100, 200, 255), // Cyan
        (200, 255, 155), // Yellowish
        (255, 155, 0),   // Orange
        (255, 255, 100), // White-orange
    ];

    let pos = brightness.clamp(0.0, 1.0) * (GRADIENT.len() - 1) as f32;
    let i = (pos as usize).min(GRADIENT.len() - 2);
    let t = pos - i as f32;
    let ((r0, g0, b0), (r1, g1, b1)) = (GRADIENT[i], GRADIENT[i + 1]);

    Color::Rgb {
        r: lerp(r0, r1, t),
        g: lerp(g0, g1, t),
        b: lerp(b0, b1, t),
    }
}

/// Maps a brightness in `0.0..=1.0` to a character from [`GLYPHS`].
fn glyph_for(brightness: f32) -> char {
    let last = GLYPHS.len() - 1;

    GLYPHS[((brightness * last as f32).round() as usize).min(last)] as char
}

/// Everything that stays fixed while the torus rotates.
struct Scene {
    /// Camera position; the camera looks along +X.
    ro: Vec3,
    /// Unit vector pointing towards the light.
    light: Vec3,
    /// Main radius (`x`) and tube radius (`y`).
    torus: Vec2,
}

impl Scene {
    /// Brightness of the torus as seen along `rd`, or `None` if the ray misses it.
    fn brightness(&self, rd: Vec3, tdir: Vec3) -> Option<f32> {
        let p = march(self.ro, rd, self.torus, tdir)?;
        let n = torus_normal(p, self.torus, tdir);

        Some(n.dot(self.light).max(MIN_BRIGHTNESS))
    }
}

/// Queues one full frame of `width` by `height` characters, with the torus axis at `tdir`.
fn draw_frame(
    out: &mut impl Write,
    scene: &Scene,
    tdir: Vec3,
    (width, height): (u16, u16),
) -> io::Result<()> {
    let aspect = width as f32 / height as f32;
    let mut current_color = Color::Reset;

    for j in 0..height {
        queue!(out, MoveTo(0, j))?; // Move to start of each line

        for i in 0..width {
            // uv in [-1, 1], correct aspect and pixel aspect
            let ux = ((i as f32 / width as f32) * 2.0 - 1.0) * aspect * PIXEL_ASPECT;
            let uy = (j as f32 / height as f32) * 2.0 - 1.0;

            // ray dir: X forward (like original: rd = normalize(1, uv.x, uv.y))
            let rd = Vec3::new(1.0, ux, uy).norm();

            let Some(brightness) = scene.brightness(rd, tdir) else {
                write!(out, " ")?;
                continue;
            };

            // Only change color when it's different from current
            let color = color_for(brightness);
            if color != current_color {
                queue!(out, SetForegroundColor(color))?;
                current_color = color;
            }

            write!(out, "{}", glyph_for(brightness))?;
        }
    }

    queue!(out, ResetColor)
}

/// Restores the terminal when dropped, so that errors and early exits are covered too.
struct TerminalGuard;

impl Drop for TerminalGuard {
    /// Undoes the setup in [`main`]; errors are ignored because nothing can be done about them.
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
fn main() -> Result<(), Box<dyn std::error::Error>> {
    // scene parameters
    let moving = 20_000; // frames
    let in_rad = 0.3_f32; // tube radius
    let out_rad = 1.2_f32; // main radius
    let scene = Scene {
        ro: Vec3::new(-2.5, 0.0, 0.0), // camera origin
        light: Vec3::new(-1.0, -1.0, -1.0).norm(),
        torus: Vec2::new(out_rad, in_rad),
    };

    // terminal setup; `out` is declared after the guard so it is flushed before the restore
    enable_raw_mode()?;
    let _guard = TerminalGuard;
    let mut out = BufWriter::with_capacity(1 << 17, stdout());
    execute!(out, EnterAlternateScreen, Hide)?;

    // rotate torus axis over time: start with (1,1,1) and rotate around Z
    let base_axis = Vec3::new(1.0, 1.0, 1.0).norm();
    let start = Instant::now();
    let mut size = (0, 0);

    for _ in 0..moving {
        let new_size = term_size()?;
        if new_size != size {
            queue!(out, Clear(ClearType::All))?;
            size = new_size;
        }

        let angle = start.elapsed().as_secs_f32() * DEGREES_PER_SECOND * (PI / 180.0);
        draw_frame(&mut out, &scene, rot_z(base_axis, angle), size)?;
        out.flush()?;

        // small delay so it’s visible; any key press (including Ctrl-C) quits
        if event::poll(Duration::from_millis(16))? && event::read()?.is_key_press() {
            break;
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    //! Checks ray hits against known geometry, and the ends of the brightness ramps.

    use super::*;

    /// Torus with the default radii.
    const TORUS: Vec2 = Vec2 { x: 1.2, y: 0.3 };

    /// Ring axis along Z, so the outer edge facing the camera is at x = -1.5.
    const AXIS: Vec3 = Vec3 {
        x: 0.0,
        y: 0.0,
        z: 1.0,
    };

    /// Rays stop on the configured surface, however far away the camera is.
    #[test]
    fn march_hits_the_true_surface() {
        for camera_x in [-2.5, -4.0, -7.0] {
            let ro = Vec3::new(camera_x, 0.0, 0.0);
            let hit = march(ro, Vec3::new(1.0, 0.0, 0.0), TORUS, AXIS).expect("ray hits");

            assert!((hit.x + 1.5).abs() < 0.01, "camera {camera_x}: {hit:?}");
        }
    }

    /// Rays just above the tube do not hit it.
    #[test]
    fn march_misses_outside_the_tube() {
        let ro = Vec3::new(-2.5, 0.0, 0.35);

        assert!(march(ro, Vec3::new(1.0, 0.0, 0.0), TORUS, AXIS).is_none());
    }

    /// The darkest and brightest surface points use the full glyph and colour range.
    #[test]
    fn brightness_uses_the_full_range() {
        assert_eq!(glyph_for(MIN_BRIGHTNESS), '.');
        assert_eq!(glyph_for(0.5), '+');
        assert_eq!(glyph_for(1.0), '@');
        assert_eq!(color_for(0.0), Color::Rgb { r: 0, g: 0, b: 150 });
        assert_eq!(
            color_for(1.0),
            Color::Rgb {
                r: 255,
                g: 255,
                b: 100
            }
        );
    }
}
