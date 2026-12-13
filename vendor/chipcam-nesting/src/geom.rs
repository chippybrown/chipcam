//! Vectors and rigid transforms (row-major 3 x 4, as SolidCraft's solid.move takes them).

pub type V3 = [f64; 3];

pub fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn scale(a: V3, s: f64) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
pub fn norm(a: V3) -> f64 {
    dot(a, a).sqrt()
}
pub fn unit(a: V3) -> Option<V3> {
    let n = norm(a);
    (n > 1e-12).then(|| scale(a, 1.0 / n))
}
/// Round tiny float noise away (-0.0, 1e-17) so axis tests are exact.
pub fn clean(a: V3) -> V3 {
    a.map(|x| if x.abs() < 1e-9 { 0.0 } else { x })
}
/// The world axis (0, 1, 2) a unit vector lies along, if it lies along one.
pub fn axis_of(a: V3) -> Option<usize> {
    (0..3).find(|&i| a[i].abs() > 1.0 - 1e-9)
}

/// A rigid transform: rows of a 3 x 3 rotation with the translation in the last column.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mat34 {
    pub r: [V3; 3],
    pub t: V3,
}

impl Mat34 {
    /// A rotation whose rows are the world directions that become the new x, y and z axes.
    pub fn from_rows(x: V3, y: V3, z: V3) -> Mat34 {
        Mat34 { r: [clean(x), clean(y), clean(z)], t: [0.0; 3] }
    }
    pub fn rotate(&self, v: V3) -> V3 {
        [dot(self.r[0], v), dot(self.r[1], v), dot(self.r[2], v)]
    }
    pub fn apply(&self, p: V3) -> V3 {
        add(self.rotate(p), self.t)
    }
    pub fn det(&self) -> f64 {
        dot(self.r[0], cross(self.r[1], self.r[2]))
    }
    /// Row-major 3 x 4 rows, the shape solid.move's matrix takes.
    pub fn rows(&self) -> [[f64; 4]; 3] {
        let row = |i: usize| [self.r[i][0], self.r[i][1], self.r[i][2], self.t[i]];
        [row(0), row(1), row(2)]
    }
}

/// Axis-aligned box of points.
pub fn bounds(points: impl IntoIterator<Item = V3>) -> Option<(V3, V3)> {
    let mut it = points.into_iter();
    let first = it.next()?;
    Some(it.fold((first, first), |(lo, hi), p| {
        ([lo[0].min(p[0]), lo[1].min(p[1]), lo[2].min(p[2])], [hi[0].max(p[0]), hi[1].max(p[1]), hi[2].max(p[2])])
    }))
}

/// The 8 corners of an axis-aligned box.
pub fn corners(lo: V3, hi: V3) -> [V3; 8] {
    let mut out = [[0.0; 3]; 8];
    for (i, c) in out.iter_mut().enumerate() {
        *c = [if i & 1 == 0 { lo[0] } else { hi[0] }, if i & 2 == 0 { lo[1] } else { hi[1] }, if i & 4 == 0 { lo[2] } else { hi[2] }];
    }
    out
}
