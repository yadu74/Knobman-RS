//! Animation curve — port of JKnobMan `AnimCurve.java`.

#[derive(Clone, Debug)]
pub struct AnimCurve {
    pub tm: [i32; 12],
    pub lv: [i32; 12],
    pub stepreso: i32,
}

impl Default for AnimCurve {
    fn default() -> Self {
        let mut c = AnimCurve { tm: [-1; 12], lv: [-1; 12], stepreso: 0 };
        c.lv[0] = 0;
        c.tm[0] = 0;
        c.lv[11] = 100;
        c.tm[11] = 100;
        c
    }
}

impl AnimCurve {
    pub fn get_val(&self, mut ratio: f64) -> f64 {
        let mut it0 = 0;
        let mut il0 = self.lv[0];
        for i in 1..12 {
            if self.tm[i] < 0 {
                continue;
            }
            let it1 = self.tm[i];
            let il1 = self.lv[i];
            if ratio * 100.0 <= self.tm[i] as f64 {
                ratio = (il0 as f64
                    + (il1 - il0) as f64 * (ratio * 100.0 - it0 as f64) / (it1 - it0) as f64)
                    / 100.0;
                break;
            }
            it0 = it1;
            il0 = il1;
        }
        if self.stepreso == 1 {
            ratio = 0.0;
        } else if self.stepreso >= 2 {
            let mut i = (ratio * self.stepreso as f64).floor() as i32;
            if i >= self.stepreso {
                i -= 1;
            }
            ratio = i as f64 / (self.stepreso - 1) as f64;
        }
        ratio
    }
}
