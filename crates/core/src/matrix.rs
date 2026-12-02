//! Affine matrix — port of JKnobMan `XYMatrix.java`.

#[derive(Clone, Copy, Debug)]
pub struct XYMatrix {
    pub a: [f64; 6],
}

impl Default for XYMatrix {
    fn default() -> Self {
        XYMatrix { a: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0] }
    }
}

impl XYMatrix {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn mul(&mut self, b: &XYMatrix) {
        let a = &self.a;
        let t = [
            a[0] * b.a[0] + a[2] * b.a[1],
            a[1] * b.a[0] + a[3] * b.a[1],
            a[0] * b.a[2] + a[2] * b.a[3],
            a[1] * b.a[2] + a[3] * b.a[3],
            a[0] * b.a[4] + a[2] * b.a[5] + a[4],
            a[1] * b.a[4] + a[3] * b.a[5] + a[5],
        ];
        self.a = t;
    }

    pub fn translate(&mut self, x: f64, y: f64) {
        let mut t = XYMatrix::new();
        t.a[4] = x;
        t.a[5] = y;
        t.mul(self);
        *self = t;
    }

    pub fn rotate(&mut self, r: f64) {
        let r = r * std::f64::consts::PI / 180.0;
        let mut t = XYMatrix::new();
        t.a[0] = r.cos();
        t.a[3] = t.a[0];
        t.a[2] = r.sin();
        t.a[1] = -t.a[2];
        t.mul(self);
        *self = t;
    }

    pub fn scale(&mut self, x: f64, y: f64) {
        let mut t = XYMatrix::new();
        t.a[0] = x;
        t.a[3] = y;
        t.mul(self);
        *self = t;
    }

    pub fn rotate_at(&mut self, r: f64, x: f64, y: f64) {
        let mut t = XYMatrix::new();
        t.translate(-x, -y);
        t.rotate(r);
        t.translate(x, y);
        t.mul(self);
        *self = t;
    }

    pub fn scale_at(&mut self, sx: f64, sy: f64, x: f64, y: f64) {
        let mut t = XYMatrix::new();
        t.translate(-x, -y);
        t.scale(sx, sy);
        t.translate(x, y);
        t.mul(self);
        *self = t;
    }

    #[inline]
    pub fn transform(&self, x: f64, y: f64) -> (f64, f64) {
        (
            x * self.a[0] + y * self.a[2] + self.a[4],
            x * self.a[1] + y * self.a[3] + self.a[5],
        )
    }
}
