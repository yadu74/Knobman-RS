//! Dynamic text expression engine — faithful port of JKnobMan `DynamicText.java`.
//! Handles patterns like "(1:99)", "(0:100:5:%03d)", "<C>", comma sequences, math exprs.

pub struct DynamicText {
    str: Vec<char>,
    p: usize,
    pi: i32,
    total: i32,
    fmt: String,
    fx: usize,
    pn1: f64,
    pn2: f64,
    pn3: f64,
}

const LOG10E: f64 = 0.4342944819032518;

impl DynamicText {
    pub fn new(s: &str) -> Self {
        let mut dt = DynamicText {
            str: s.chars().collect(),
            p: 0,
            pi: 0,
            total: 0,
            fmt: "%d".to_string(),
            fx: 0,
            pn1: 0.0,
            pn2: 0.0,
            pn3: 0.0,
        };
        dt.total = dt.count();
        dt
    }

    fn ch(&self, p: usize) -> char {
        self.str.get(p).copied().unwrap_or('\0')
    }
    fn skip(&self, mut p: usize) -> usize {
        while self.ch(p) == ' ' {
            p += 1;
        }
        p
    }
    fn digit(c: char) -> bool {
        c.is_ascii_digit()
    }
    fn starts_with(&self, p: usize, s: &str) -> bool {
        let sc: Vec<char> = s.chars().collect();
        if p + sc.len() > self.str.len() {
            return false;
        }
        self.str[p..p + sc.len()] == sc[..]
    }

    fn eval0(&mut self, p: usize, rval: f64) -> f64 {
        match self.ch(p) {
            'x' => {
                self.p = p + 1;
                rval
            }
            '(' => {
                let d = self.eval(p + 1, rval);
                if self.ch(self.p) == ')' {
                    self.p += 1;
                }
                d
            }
            '-' => -self.eval0(p + 1, rval),
            '+' => self.eval0(p + 1, rval),
            _ => self.get_a_num(p),
        }
    }

    fn eval1(&mut self, p: usize, rval: f64) -> f64 {
        if self.starts_with(p, "pow(") {
            let d = self.eval(p + 4, rval);
            if self.ch(self.p) == ',' {
                self.p += 1;
            }
            let d = d.powf(self.eval(self.p, rval));
            if self.ch(self.p) == ')' {
                self.p += 1;
            }
            return d;
        }
        if self.starts_with(p, "exp(") {
            let d = self.eval(p + 4, rval);
            if self.ch(self.p) == ')' {
                self.p += 1;
            }
            return d.exp();
        }
        if self.starts_with(p, "log(") {
            let d = self.eval(p + 4, rval);
            if self.ch(self.p) == ')' {
                self.p += 1;
            }
            return d.ln();
        }
        if self.starts_with(p, "log10(") {
            let d = self.eval(p + 6, rval);
            if self.ch(self.p) == ')' {
                self.p += 1;
            }
            return LOG10E * d.ln();
        }
        if self.starts_with(p, "sqrt(") {
            let d = self.eval(p + 5, rval);
            if self.ch(self.p) == ')' {
                self.p += 1;
            }
            return d.sqrt();
        }
        self.eval0(p, rval)
    }

    fn eval2(&mut self, p: usize, rval: f64) -> f64 {
        let mut d = self.eval1(p, rval);
        loop {
            match self.ch(self.p) {
                '*' => d *= self.eval1(self.p + 1, rval),
                '/' => d /= self.eval1(self.p + 1, rval),
                _ => break,
            }
        }
        d
    }

    fn eval3(&mut self, p: usize, rval: f64) -> f64 {
        let mut d = self.eval2(p, rval);
        loop {
            match self.ch(self.p) {
                '+' => d += self.eval2(self.p + 1, rval),
                '-' => d -= self.eval2(self.p + 1, rval),
                _ => break,
            }
        }
        d
    }

    fn eval(&mut self, p: usize, rval: f64) -> f64 {
        self.eval3(p, rval)
    }

    fn wsprintf(&mut self, mut rval: f64) -> String {
        if self.fx != 0 {
            rval = self.eval(self.fx, rval);
        }
        let mut out = String::new();
        let mut pcs = 4;
        let mut w = 0usize;
        let mut z = false;
        let mut plus = false;
        let f: Vec<char> = self.fmt.chars().collect();
        let mut i = 0usize;
        while i < f.len() {
            if f[i] == '%' {
                let mut strv = String::new();
                i += 1;
                if i >= f.len() {
                    break;
                }
                if f[i] == '+' {
                    i += 1;
                    if i >= f.len() {
                        break;
                    }
                    if rval >= 0.0 {
                        plus = true;
                    }
                }
                if f[i] == '0' {
                    z = true;
                    i += 1;
                    if i >= f.len() {
                        break;
                    }
                }
                if Self::digit(f[i]) {
                    w = f[i] as usize - '0' as usize;
                    i += 1;
                    if i >= f.len() {
                        break;
                    }
                }
                if f[i] == '.' {
                    i += 1;
                    if i >= f.len() {
                        break;
                    }
                    pcs = 0;
                    if Self::digit(f[i]) {
                        pcs = f[i] as i32 - '0' as i32;
                        i += 1;
                    }
                }
                if i >= f.len() {
                    break;
                }
                match f[i] {
                    'd' => strv = format!("{}", rval as i32),
                    'f' => strv = format!("{:.*}", pcs.max(0) as usize, rval),
                    'x' => strv = format!("{:x}", rval as i32),
                    'X' => strv = format!("{:X}", rval as i32),
                    _ => {}
                }
                if w != 0 {
                    let pad = if z { "00000000" } else { "        " };
                    let s = format!("{pad}{strv}");
                    let chars: Vec<char> = s.chars().collect();
                    strv = chars[chars.len().saturating_sub(w)..].iter().collect();
                }
                if plus {
                    strv = format!("+{strv}");
                }
                out.push_str(&strv);
                i += 1;
                continue;
            }
            out.push(f[i]);
            i += 1;
        }
        out
    }

    fn get_a_num(&mut self, mut p: usize) -> f64 {
        let mut sign = 1.0;
        let mut frac = 0.0;
        let mut n1: i64 = 0;
        p = self.skip(p);
        if self.ch(p) == '-' {
            sign = -1.0;
            p += 1;
        }
        p = self.skip(p);
        while Self::digit(self.ch(p)) {
            n1 = n1 * 10 + (self.ch(p) as i64 - '0' as i64);
            p += 1;
        }
        if self.ch(p) == '.' {
            let mut dp = 0.1;
            p += 1;
            while Self::digit(self.ch(p)) {
                frac += dp * (self.ch(p) as i64 - '0' as i64) as f64;
                dp *= 0.1;
                p += 1;
            }
        }
        self.p = self.skip(p);
        sign * (n1 as f64 + frac)
    }

    fn check_num(&mut self, p: usize) -> i32 {
        let mut iparen = 0;
        self.fx = 0;
        self.fmt = "%d".to_string();
        let r1 = self.get_a_num(p + 1);
        if self.ch(self.p) != ':' {
            return -1;
        }
        let r2 = self.get_a_num(self.p + 1);
        let mut r3 = 1.0;
        if self.ch(self.p) == ':' {
            if (Self::digit(self.ch(self.p + 1)) || self.ch(self.p + 1) == '.')
                && {
                    r3 = self.get_a_num(self.p + 1);
                    r3 == 0.0
                }
            {
                r3 = 1.0;
            }
            if self.ch(self.p) == ':' {
                self.p += 1;
                self.fmt = String::new();
                while self.ch(self.p) != ')' && self.ch(self.p) != ':' && self.p < self.str.len() {
                    self.fmt.push(self.ch(self.p));
                    self.p += 1;
                }
            }
            if self.ch(self.p) == ':' {
                self.p += 1;
                self.fx = self.p;
                iparen = 0;
                while self.p < self.str.len() && self.ch(self.p) != ':' {
                    if self.ch(self.p) == '(' {
                        iparen += 1;
                    }
                    if self.ch(self.p) == ')' {
                        iparen -= 1;
                        if iparen < 0 {
                            break;
                        }
                    }
                    self.p += 1;
                }
            }
        }
        if self.ch(self.p) != ')' {
            return -1;
        }
        self.pn1 = r1;
        self.pn2 = r2;
        self.pn3 = r3;
        ((r1 - r2).abs() / r3) as i32
    }

    fn count(&mut self) -> i32 {
        let mut i = 1;
        let mut p = 0usize;
        while p < self.str.len() {
            if self.ch(p) == ',' {
                i += 1;
                p += 1;
                continue;
            }
            if self.ch(p) == '(' {
                let j = self.check_num(p);
                if j > 0 {
                    p = self.p;
                    i += j;
                }
            }
            p += 1;
        }
        i
    }

    fn get_next(&mut self, mut p: usize) -> String {
        let mut out = String::new();
        let p_start = p;
        loop {
            if self.ch(p) == '(' {
                let i = self.check_num(p);
                if i >= 0 {
                    let v = if self.pn2 >= self.pn1 {
                        self.pn1 + self.pi as f64 * self.pn3
                    } else {
                        self.pn1 - self.pi as f64 * self.pn3
                    };
                    out.push_str(&self.wsprintf(v));
                    self.pi += 1;
                    self.p += 1;
                    while self.p < self.str.len() && self.str[self.p] != ',' {
                        out.push(self.str[self.p]);
                        self.p += 1;
                    }
                    if self.pi > i {
                        self.pi = 0;
                        self.p = self.skip(self.p);
                        if self.p < self.str.len() && self.str[self.p] == ',' {
                            self.p += 1;
                        }
                    } else {
                        self.p = p_start;
                    }
                    return out;
                }
            }
            if p >= self.str.len() {
                break;
            }
            let c = self.str[p];
            p += 1;
            if c == ',' {
                break;
            }
            out.push(c);
        }
        self.p = p;
        out
    }

    fn get_item(&mut self, mut n: i32) -> String {
        let mut p = 0usize;
        self.pi = 0;
        let mut item = String::new();
        if n >= self.total {
            n = self.total - 1;
        }
        while n >= 0 {
            item = self.get_next(p);
            p = self.p;
            n -= 1;
        }
        item
    }

    pub fn get(&mut self, frame: i32, maxframe: i32) -> String {
        if maxframe <= 1 {
            self.get_item(0)
        } else {
            self.get_item(self.total * frame / (maxframe - 1))
        }
    }
}
