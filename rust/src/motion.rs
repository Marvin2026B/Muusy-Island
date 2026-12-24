// Same two damped axes and timing as the original IslandAnimationDriver.
#[derive(Default)]
pub struct Morph {
    pub x: f32,
    pub y: f32,
    pub fade: f32,
    from: [f32; 3],
    pub zoom: f32,
    zoom0: f32,
    pub opening: bool,
    pub active: bool,
    start: f32,
}
pub fn spring(t: f32, d: f32, k: f32) -> f32 {
    if t <= 0. {
        return 0.;
    }
    let decay = d * k;
    let ring = k * (1. - d * d).sqrt();
    1. - (-decay * t).exp() * ((ring * t).cos() + decay / ring * (ring * t).sin())
}
impl Morph {
    pub fn step(&mut self, open: bool, time: f32) -> bool {
        if open != self.opening {
            self.from = [self.x, self.y, self.fade];
            self.zoom0 = self.zoom;
            self.start = time;
            self.active = true;
            self.opening = open;
        }
        if !self.active {
            return false;
        }
        let (d, k) = if open { (0.68, 15.5) } else { (0.84, 19.) };
        let t = time - self.start;
        let end = if open { 1. } else { 0. };
        if t >= 6. / (d * k) + 0.07 {
            self.x = end;
            self.y = end;
            self.fade = end;
            self.zoom = if open { 1. } else { 0.94 };
            self.active = false;
            return true;
        }
        let interp = |v: f32, p: f32| v + (end - v) * p;
        self.x = interp(self.from[0], spring(if open { t } else { t - 0.07 }, d, k));
        self.y = interp(self.from[1], spring(if open { t - 0.07 } else { t }, d, k));
        let phase = if open { (t - 0.12) / 0.30 } else { t / 0.14 };
        self.zoom = if open {
            0.92 + 0.08 * spring(t - 0.1, 0.72, 17.)
        } else {
            self.zoom0 + (0.94 - self.zoom0) * (1. - (1. - phase.clamp(0., 1.)).powi(3))
        };
        self.fade = interp(self.from[2], 1. - (1. - phase.clamp(0., 1.)).powi(3));
        true
    }
}
#[test]
fn reverses_without_jump() {
    let mut m = Morph::default();
    m.step(true, 0.);
    m.step(true, 0.06);
    assert!(m.x > 0. && m.y == 0.);
    m.step(true, 0.21);
    let y = m.y;
    m.step(false, 0.21);
    assert_eq!(m.y, y);
    m.step(false, 1.);
    assert_eq!(m.y, 0.);
    assert!(!m.active);
    m.step(true, 1.);
    m.step(true, 2.);
    assert_eq!(m.fade, 1.)
}

#[derive(Default)]
pub struct Spectrum {
    fast: f32,
    slow: f32,
    ceiling: f32,
    kick: f32,
    pub bars: [f32; 7],
}
impl Spectrum {
    pub fn step(&mut self, raw: f32, playing: bool, t: f32, dt: f32) -> bool {
        let raw = if playing { raw.clamp(0., 1.) } else { 0. };
        self.fast +=
            (raw - self.fast) * (1. - (-dt * if raw > self.fast { 35. } else { 9. }).exp());
        self.slow += (raw - self.slow) * (1. - (-dt * 1.5).exp());
        self.ceiling = raw.max(self.ceiling * (-dt * 0.35).exp());
        let sound = self.ceiling > 0.002;
        let level = if sound {
            (self.fast / self.ceiling).min(1.)
        } else {
            0.45
        };
        self.kick *= (-dt * 6.).exp();
        if sound && self.kick < 0.35 && self.fast > self.slow * 1.22 + self.ceiling * 0.03 {
            self.kick = 1.
        }
        let rate = [5.3, 7.1, 4.4, 6.2, 4.9, 7.7, 5.8];
        let shape = [0.58, 0.78, 0.92, 1., 0.92, 0.78, 0.58];
        let mut changed = false;
        for (i, b) in self.bars.iter_mut().enumerate() {
            let wobble = 0.5
                + 0.25 * (t * rate[i] + i as f32 * 2.1).sin()
                + 0.25 * (t * rate[(i + 3) % 7] * 0.61 + i as f32).sin();
            let energy = 0.22 * level + 0.58 * level * wobble + 0.42 * self.kick;
            let goal = if playing {
                (0.08 + 0.90 * shape[i] * energy).min(0.98)
            } else {
                0.07
            };
            changed |= *b != goal;
            *b += (goal - *b) * (1. - (-dt * if goal > *b { 55. } else { 11. }).exp());
            if (*b - goal).abs() < 0.001 {
                *b = goal
            }
        }
        changed
    }
}
#[test]
fn pause_settles() {
    let mut s = Spectrum::default();
    s.step(0.9, true, 0., 0.03);
    assert!(s.bars[3] > 0.3);
    for _ in 0..60 {
        s.step(0., false, 1., 0.02);
    }
    assert_eq!(s.bars, [0.07; 7]);
}

pub fn lift_step((x, v): (f32, f32), target: f32, dt: f32) -> (f32, f32) {
    let offset = x - target;
    let b = (v + 19.2 * offset) / 14.4;
    let (sin, cos) = (14.4 * dt).sin_cos();
    let e = (-19.2 * dt).exp();
    (
        target + e * (offset * cos + b * sin),
        e * (v * cos - (19.2 * b + 14.4 * offset) * sin),
    )
}
pub fn like_pose(t: f32, on: bool) -> (f32, f32) {
    let (press, from, velocity, d, k) = if on {
        (0.07, 0.8, 8.5, 0.45, 20.)
    } else {
        (0.06, 0.86, 0., 0.7, 26.)
    };
    let scale = if t < press {
        1. + (from - 1.) * t / press
    } else {
        let age = t - press;
        let decay = d * k;
        let osc = k * (1f32 - d * d).sqrt();
        let b = (velocity + decay * (from - 1.)) / osc;
        1. + (-decay * age).exp() * ((from - 1.) * (osc * age).cos() + b * (osc * age).sin())
    };
    let angle = if on {
        -16. * (1. - spring(t, 0.38, 20.))
    } else {
        0.
    };
    (scale, angle.to_radians())
}
pub fn panel(t: f32, closing: bool) -> (f32, f32, f32, f32) {
    if closing {
        let u = (t / 0.25).clamp(0., 1.);
        let ease = u.powi(3);
        (
            1. - 0.84 * ease,
            ease,
            (1. - (t - 0.06) / 0.19).clamp(0., 1.),
            10. * u,
        )
    } else {
        (
            0.16 + 0.84 * spring(t, 0.74, 15.),
            1. - spring(t, 0.8, 15.),
            (t / 0.17).min(1.),
            14. * (1. - (t / 0.28).min(1.).powi(3)),
        )
    }
}
#[test]
fn poses() {
    assert!((like_pose(0.07, true).0 - 0.8).abs() < 0.001);
    assert_eq!(panel(0., false).2, 0.);
    assert_eq!(panel(0.25, true).2, 0.);
    let a = lift_step((0., 0.), 1., 0.08);
    let b = lift_step(lift_step((0., 0.), 1., 0.04), 1., 0.04);
    assert!((a.0 - b.0).abs() < 1e-5)
}
