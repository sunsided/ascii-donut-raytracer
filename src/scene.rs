//! The torus scene: geometry, shading and camera, independent of where it is displayed.

use std::f32::consts::PI;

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

/// Red, green and blue components.
pub type Rgb = (u8, u8, u8);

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
    // split p into its height along tdir and its distance from the axis, which also works on the
    // axis itself; the tube centre is at height 0 and distance t.x
    let height = p.dot(tdir);
    let radius = p.sub(tdir.mul(height)).len();

    (radius - t.x).hypot(height) - t.y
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
fn color_for(brightness: f32) -> Rgb {
    /// Evenly spaced RGB gradient stops.
    const GRADIENT: [Rgb; 6] = [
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

    (lerp(r0, r1, t), lerp(g0, g1, t), lerp(b0, b1, t))
}

/// Maps a brightness in `0.0..=1.0` to a character from [`GLYPHS`].
fn glyph_for(brightness: f32) -> char {
    let last = GLYPHS.len() - 1;

    GLYPHS[((brightness * last as f32).round() as usize).min(last)] as char
}

/// The scene at one moment in time.
pub struct Scene {
    /// Camera position; the camera looks along +X.
    ro: Vec3,
    /// Unit vector pointing towards the light.
    light: Vec3,
    /// Main radius (`x`) and tube radius (`y`).
    torus: Vec2,
    /// Unit vector along the axis of the torus.
    tdir: Vec3,
}

impl Scene {
    /// The scene `seconds` after the start of the animation.
    pub fn at(seconds: f32) -> Self {
        let in_rad = 0.3_f32; // tube radius
        let out_rad = 1.2_f32; // main radius

        // rotate torus axis over time: start with (1,1,1) and rotate around Z
        let base_axis = Vec3::new(1.0, 1.0, 1.0).norm();
        let angle = seconds * DEGREES_PER_SECOND * (PI / 180.0);

        Self {
            ro: Vec3::new(-2.5, 0.0, 0.0), // camera origin
            light: Vec3::new(-1.0, -1.0, -1.0).norm(),
            torus: Vec2::new(out_rad, in_rad),
            tdir: rot_z(base_axis, angle),
        }
    }

    /// Character and colour at column `i`, row `j` of a `width` by `height` character grid, or
    /// `None` where the background shows.
    pub fn cell(&self, i: u16, j: u16, (width, height): (u16, u16)) -> Option<(char, Rgb)> {
        let aspect = width as f32 / height as f32;

        // uv in [-1, 1], correct aspect and pixel aspect
        let ux = ((i as f32 / width as f32) * 2.0 - 1.0) * aspect * PIXEL_ASPECT;
        let uy = (j as f32 / height as f32) * 2.0 - 1.0;

        // ray dir: X forward (like original: rd = normalize(1, uv.x, uv.y))
        let rd = Vec3::new(1.0, ux, uy).norm();

        let p = march(self.ro, rd, self.torus, self.tdir)?;
        let n = torus_normal(p, self.torus, self.tdir);
        let brightness = n.dot(self.light).max(MIN_BRIGHTNESS);

        Some((glyph_for(brightness), color_for(brightness)))
    }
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

    /// A camera in the middle of the hole sees the inner edge, not a surface right in front of it.
    #[test]
    fn march_from_the_centre_hits_the_inner_edge() {
        let hit = march(Vec3::default(), Vec3::new(1.0, 0.0, 0.0), TORUS, AXIS).expect("ray hits");

        assert!((hit.x - 0.9).abs() < 0.01, "{hit:?}");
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
        assert_eq!(color_for(0.0), (0, 0, 150));
        assert_eq!(color_for(1.0), (255, 255, 100));
    }
}
