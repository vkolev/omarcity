//! Convex solids and the rays that hit them.

use crate::style::Paint;

pub type V3 = [f32; 3];

pub fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn along(origin: V3, direction: V3, t: f32) -> V3 {
    [origin[0] + direction[0] * t, origin[1] + direction[1] * t, origin[2] + direction[2] * t]
}

fn unit(v: V3) -> V3 {
    let length = dot(v, v).sqrt();
    [v[0] / length, v[1] / length, v[2] / length]
}

/// A box in space: smallest corner and largest corner.
#[derive(Clone, Copy, Debug)]
pub struct Bounds {
    pub min: V3,
    pub max: V3,
}

/// A convex solid: everything behind all of its planes, and inside its ball if it has one.
pub struct Solid {
    planes: Vec<(V3, f32)>,
    ball: Option<(V3, V3)>,
    pub bounds: Bounds,
    /// Paint for walls, and for anything that faces the sky.
    pub wall: Paint,
    pub top: Paint,
}

/// Where a ray passes through a solid. `normal` belongs to the far end.
pub struct Span {
    pub near: f32,
    pub far: f32,
    pub normal: V3,
}

impl Solid {
    fn new(bounds: Bounds, wall: Paint, top: Paint) -> Self {
        Self { planes: Vec::new(), ball: None, bounds, wall, top }
    }

    /// Adds the plane through `point` facing `normal`.
    fn cut(mut self, normal: V3, point: V3) -> Self {
        let normal = unit(normal);
        self.planes.push((normal, dot(normal, point)));
        self
    }

    fn sides(self) -> Self {
        let Bounds { min, max } = self.bounds;
        self.cut([-1.0, 0.0, 0.0], min)
            .cut([0.0, -1.0, 0.0], min)
            .cut([0.0, 0.0, -1.0], min)
            .cut([1.0, 0.0, 0.0], max)
            .cut([0.0, 1.0, 0.0], max)
    }

    /// The same solid somewhere else. Not for round ones.
    pub fn shifted(mut self, (dx, dy): (f32, f32)) -> Self {
        for (normal, distance) in &mut self.planes {
            *distance += normal[0] * dx + normal[1] * dy;
        }
        for corner in [&mut self.bounds.min, &mut self.bounds.max] {
            corner[0] += dx;
            corner[1] += dy;
        }
        self
    }

    /// The same solid a quarter turn clockwise on a lot `depth` units deep, which then lies at
    /// the same place on the turned lot.
    pub fn turned(mut self, depth: f32) -> Self {
        // A point (x, y) moves to (depth - y, x), and a direction (x, y) to (-y, x).
        for (normal, distance) in &mut self.planes {
            *distance -= normal[1] * depth;
            *normal = [-normal[1], normal[0], normal[2]];
        }
        if let Some((centre, radius)) = &mut self.ball {
            *centre = [depth - centre[1], centre[0], centre[2]];
            *radius = [radius[1], radius[0], radius[2]];
        }
        let Bounds { min, max } = self.bounds;
        self.bounds = Bounds { min: [depth - max[1], min[0], min[2]], max: [depth - min[1], max[0], max[2]] };
        for paint in [&mut self.wall, &mut self.top] {
            paint.door = paint.door.map(|wall| wall.turned(1));
        }
        self
    }

    pub fn cuboid(b: Bounds, wall: Paint, top: Paint) -> Self {
        Self::new(b, wall, top).sides().cut([0.0, 0.0, 1.0], b.max)
    }

    /// A bar along one axis. `low` and `high` give its underside and top at both ends.
    pub fn bar(
        along_x: bool,
        ends: (f32, f32),
        side: (f32, f32),
        low: (f32, f32),
        high: (f32, f32),
        wall: Paint,
        top: Paint,
    ) -> Self {
        let place = |l: f32, w: f32, z: f32| if along_x { [l, w, z] } else { [w, l, z] };
        let bounds = Bounds {
            min: place(ends.0, side.0, low.0.min(low.1)),
            max: place(ends.1, side.1, high.0.max(high.1)),
        };
        let length = ends.1 - ends.0;
        Self::new(bounds, wall, top)
            .sides()
            .cut(place(high.0 - high.1, 0.0, length), place(ends.0, side.0, high.0))
            .cut(place(low.1 - low.0, 0.0, -length), place(ends.0, side.0, low.0))
    }

    /// A roof with slopes on the chosen sides. `run` is how far each slope goes before the ridge.
    fn sloped(b: Bounds, wall: Paint, top: Paint, run_x: Option<f32>, run_y: Option<f32>) -> Self {
        let rise = b.max[2] - b.min[2];
        let mut solid = Self::new(b, wall, top).sides().cut([0.0, 0.0, 1.0], b.max);
        for (axis, run) in [(0, run_x), (1, run_y)] {
            if let Some(run) = run {
                for (sign, point) in [(-1.0, b.min), (1.0, b.max)] {
                    let mut normal = [0.0, 0.0, run];
                    normal[axis] = sign * rise;
                    solid = solid.cut(normal, [point[0], point[1], b.min[2]]);
                }
            }
        }
        solid
    }

    pub fn gable(b: Bounds, wall: Paint, top: Paint, ridge_along_x: bool) -> Self {
        let (w, d) = (b.max[0] - b.min[0], b.max[1] - b.min[1]);
        if ridge_along_x {
            Self::sloped(b, wall, top, None, Some(d / 2.0))
        } else {
            Self::sloped(b, wall, top, Some(w / 2.0), None)
        }
    }

    pub fn hip(b: Bounds, wall: Paint, top: Paint) -> Self {
        let run = (b.max[0] - b.min[0]).min(b.max[1] - b.min[1]) / 2.0;
        Self::sloped(b, wall, top, Some(run), Some(run))
    }

    pub fn pyramid(b: Bounds, wall: Paint, top: Paint) -> Self {
        let (w, d) = (b.max[0] - b.min[0], b.max[1] - b.min[1]);
        Self::sloped(b, wall, top, Some(w / 2.0), Some(d / 2.0))
    }

    /// One slope, falling towards the viewer.
    pub fn shed(b: Bounds, wall: Paint, top: Paint, along_x: bool) -> Self {
        let rise = b.max[2] - b.min[2];
        let axis = if along_x { 1 } else { 0 };
        let mut normal = [0.0, 0.0, b.max[axis] - b.min[axis]];
        normal[axis] = rise;
        Self::new(b, wall, top).sides().cut(normal, [b.max[0], b.max[1], b.min[2]])
    }

    /// An upright cylinder, or a cone when `pointed`.
    pub fn round(b: Bounds, wall: Paint, top: Paint, pointed: bool) -> Self {
        const FACETS: usize = 16;
        let centre = [(b.min[0] + b.max[0]) / 2.0, (b.min[1] + b.max[1]) / 2.0];
        let radius = (b.max[0] - b.min[0]).min(b.max[1] - b.min[1]) / 2.0;
        let lean = if pointed { radius / (b.max[2] - b.min[2]) } else { 0.0 };
        let mut solid = Self::new(b, wall, top).cut([0.0, 0.0, -1.0], b.min).cut([0.0, 0.0, 1.0], b.max);
        for i in 0..FACETS {
            let (sin, cos) = (i as f32 / FACETS as f32 * std::f32::consts::TAU).sin_cos();
            let foot = [centre[0] + cos * radius, centre[1] + sin * radius, b.min[2]];
            solid = solid.cut([cos, sin, lean], foot);
        }
        solid
    }

    /// The whole ellipsoid that fills the bounds.
    pub fn ball(b: Bounds, paint: Paint) -> Self {
        let half = |i: usize| (b.max[i] - b.min[i]) / 2.0;
        let centre = [b.min[0] + half(0), b.min[1] + half(1), b.min[2] + half(2)];
        let mut solid = Self::new(b, paint.clone(), paint);
        solid.ball = Some((centre, [half(0), half(1), half(2)]));
        solid
    }

    /// The top half of an ellipsoid, filling the bounds.
    pub fn dome(b: Bounds, paint: Paint) -> Self {
        let low = b.min[2] - (b.max[2] - b.min[2]);
        let whole = Bounds { min: [b.min[0], b.min[1], low], max: b.max };
        let mut solid = Self::ball(whole, paint).cut([0.0, 0.0, -1.0], b.min);
        solid.bounds = b;
        solid
    }

    pub fn span(&self, origin: V3, direction: V3) -> Option<Span> {
        let mut span = Span { near: f32::NEG_INFINITY, far: f32::INFINITY, normal: [0.0, 0.0, 1.0] };
        for &(normal, distance) in &self.planes {
            let speed = dot(normal, direction);
            let gap = distance - dot(normal, origin);
            if speed.abs() < 1e-6 {
                if gap < 0.0 {
                    return None;
                }
            } else if speed > 0.0 {
                if gap / speed < span.far {
                    span.far = gap / speed;
                    span.normal = normal;
                }
            } else {
                span.near = span.near.max(gap / speed);
            }
        }
        if let Some((centre, radius)) = self.ball {
            let scale = |v: V3, i: usize| v[i] / radius[i];
            let o = [0, 1, 2].map(|i| (origin[i] - centre[i]) / radius[i]);
            let d = [0, 1, 2].map(|i| scale(direction, i));
            let (a, b, c) = (dot(d, d), dot(o, d), dot(o, o) - 1.0);
            let root = b * b - a * c;
            if root <= 0.0 {
                return None;
            }
            let (enter, leave) = ((-b - root.sqrt()) / a, (-b + root.sqrt()) / a);
            span.near = span.near.max(enter);
            if leave < span.far {
                span.far = leave;
                span.normal = unit(along(o, d, leave));
            }
        }
        (span.near < span.far).then_some(span)
    }
}
