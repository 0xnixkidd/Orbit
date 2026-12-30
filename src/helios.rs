//! HELIOS – a short, deterministic ring race. Coordinates in the flight model
//! are in world units, with the player's plane of travel at projection scale 1.
use crate::gfx::Canvas;
use std::f32::consts::TAU;

const DURATION: f32 = 60.0;
const WHITE: u32 = 0xfff8fbff;
const GOLD: u32 = 0xffffc16d;
const ICE: u32 = 0xff81faff;
const NAVY: u32 = 0xff0c1934;
const R: f32 = 105.0;
const SPEED: f32 = 540.0;

#[derive(PartialEq, Eq, Debug, Clone, Copy)]
enum Phase {
    Title,
    Flight,
    Paused,
    Finish,
}

#[derive(Clone, Copy)]
struct Gate {
    t: f32,
    x: f32,
    y: f32,
}

pub struct Helios {
    phase: Phase,
    course: Vec<Gate>,
    clock: f32,
    time: f32,
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    next: usize,
    hits: usize,
    streak: u32,
    score: u32,
    best: u32,
    record: bool,
    burst: (f32, f32),
}

impl Helios {
    pub fn new() -> Self {
        let mut course = Vec::with_capacity(42);
        let mut t = 2.15;
        while t < DURATION - 0.25 {
            let i = course.len() as f32;
            course.push(Gate {
                t,
                x: 365.0 * (i * 0.83).sin() + 80.0 * (i * 1.39).sin(),
                y: 156.0 * (i * 1.12).sin() - 47.0 * (i * 0.55).sin().powi(2),
            });
            t += 1.83 - t * 0.011;
        }
        Self {
            phase: Phase::Title,
            course,
            clock: 0.0,
            time: 0.0,
            x: 0.0,
            y: 0.0,
            vx: 0.0,
            vy: 0.0,
            next: 0,
            hits: 0,
            streak: 0,
            score: 0,
            best: 0,
            record: false,
            burst: (0.0, 0.0),
        }
    }

    pub fn action(&mut self) {
        match self.phase {
            Phase::Flight => self.pause(),
            Phase::Paused => self.phase = Phase::Flight,
            Phase::Title | Phase::Finish => {
                *self = Self {
                    best: self.best,
                    phase: Phase::Flight,
                    ..Self::new()
                };
            }
        }
    }

    pub fn pause(&mut self) {
        if self.phase == Phase::Flight {
            self.phase = Phase::Paused;
        }
    }

    fn aligned(&self, g: Gate) -> bool {
        (g.x - self.x).hypot(g.y - self.y) <= R
    }

    pub fn tick(&mut self, dt: f32, dx: f32, dy: f32) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        if self.phase == Phase::Title {
            self.clock = (self.clock + dt) % 3600.0;
            return;
        }
        if self.phase != Phase::Flight {
            return;
        }
        let end = (self.time + dt).min(DURATION);
        let speed = SPEED / dx.hypot(dy).max(1.0);
        // Exact integral of exponentially damped steering. Split at each gate
        // so the hit test samples the crossing, even at low frame rates.
        while self.time < end {
            let gate = self.course.get(self.next).copied();
            let stop = gate.map_or(end, |g| g.t.min(end));
            let step = stop - self.time;
            let k = 1.0 - (-18.0 * step).exp();
            let ax = dx * speed - self.vx;
            let ay = dy * speed - self.vy;
            self.x = (self.x + dx * speed * step - ax * k / 18.0).clamp(-580.0, 580.0);
            self.y = (self.y + dy * speed * step - ay * k / 18.0).clamp(-350.0, 265.0);
            self.vx += ax * k;
            self.vy += ay * k;
            self.time = stop;
            self.clock += step;
            if let Some(g) = gate {
                if stop == g.t {
                    self.next += 1;
                    if self.aligned(g) {
                        self.streak += 1;
                        self.hits += 1;
                        self.score += 100 * self.streak.min(5);
                        self.burst = (800.0 + g.x - self.x * 0.32, 576.0 + g.y - self.y * 0.32);
                    } else {
                        self.streak = 0;
                    }
                }
            }
        }
        if self.time >= DURATION {
            self.record = self.score > self.best;
            self.best = self.best.max(self.score);
            self.phase = Phase::Finish;
        }
    }

    pub fn draw(&self, c: &Canvas) {
        sky(c, self.clock, self.x);
        if self.phase != Phase::Flight {
            self.menu(c);
            return;
        }
        let sx = 800.0 + self.x * 0.68;
        let sy = 576.0 + self.y * 0.68;
        for (i, g) in self.course.iter().enumerate().rev() {
            let d = g.t - self.time;
            if !(-0.5..6.2).contains(&d) {
                continue;
            }
            let z = 1.0 / (1.0 + d * if d < 0.0 { 1.33 } else { 0.86 });
            let gx = 800.0 + (g.x - self.x * 0.32) * z;
            let gy = 381.0 + (195.0 + g.y - self.y * 0.32) * z;
            let opacity = if i == self.next {
                1.0
            } else if d < 0.0 {
                1.0 + d * 2.0
            } else {
                (1.0 - d / 6.2) * 0.75
            };
            let lit = if d < 0.0 {
                self.streak > 0
            } else {
                i == self.next && self.aligned(*g)
            };
            hoop(c, gx, gy, z * R, self.clock, lit, opacity);
        }
        // A marker in the ship's plane gives an unambiguous vertical target
        // even when foreshortening places the next ring close to the horizon.
        if let Some(&g) = self.course.get(self.next) {
            if !self.aligned(g) {
                let x = 800.0 + g.x * 0.68;
                let y = 576.0 + g.y * 0.68;
                c.line(sx, sy, x, y, 2.0, 0x85ffedbd);
                c.disc(x, y, 12.0, 0xb4222345);
                c.poly(
                    &[(x - 9.0, y), (x, y - 9.0), (x + 9.0, y), (x, y + 9.0)],
                    GOLD,
                );
            }
        }
        ship(c, sx, sy, 0.85, self.vx * 0.00075, self.clock);
        if self.next > 0 {
            let age = self.time - self.course[self.next - 1].t;
            if age < 0.78 {
                let hit = self.streak > 0;
                let opacity = (3.5 * (0.78 - age)).min(1.0);
                let msg = if hit {
                    format!("+{}", 100 * self.streak.min(5))
                } else {
                    "Мимо".into()
                };
                c.text(
                    &msg,
                    600.0,
                    113.0 - age * 23.0,
                    400.0,
                    62.0,
                    40.0,
                    true,
                    fade(if hit { ICE } else { WHITE }, opacity),
                    1,
                );
                if hit && age < 0.5 {
                    for i in 0..18 {
                        let (a, b) = (TAU * i as f32 / 18.0).sin_cos();
                        let r = R + age * (250.0 + 95.0 * (i % 4) as f32);
                        let (x, y) = self.burst;
                        c.line(
                            x + r * a,
                            y + r * b,
                            x + (r + 16.0) * a,
                            y + (r + 16.0) * b,
                            4.0,
                            fade(if i % 2 == 0 { ICE } else { WHITE }, 1.0 - age * 2.0),
                        );
                    }
                }
            }
        }
        let left = (DURATION - self.time).ceil() as i32;
        c.fill(
            0.0,
            0.0,
            1600.0 * (DURATION - self.time) / DURATION,
            5.0,
            GOLD,
        );
        c.text("ОЧКИ", 55.0, 25.0, 250.0, 30.0, 19.0, true, GOLD, 0);
        c.text(
            &self.score.to_string(),
            52.0,
            49.0,
            280.0,
            65.0,
            49.0,
            true,
            WHITE,
            0,
        );
        c.text(
            &format!("{}:{:02}", left / 60, left % 60),
            590.0,
            32.0,
            420.0,
            65.0,
            48.0,
            true,
            if left <= 10 { GOLD } else { WHITE },
            1,
        );
        c.text("КОЛЬЦА", 1250.0, 25.0, 295.0, 30.0, 19.0, true, GOLD, 2);
        c.text(
            &format!("{} / {}", self.hits, self.course.len()),
            1248.0,
            49.0,
            300.0,
            65.0,
            44.0,
            true,
            WHITE,
            2,
        );
        c.gradient(0.0, 800.0, 1600.0, 100.0, 0x0008122e, 0xe308122e);
        if self.streak > 1 {
            c.text(
                &format!("Серия {}    ×{}", self.streak, self.streak.min(5)),
                54.0,
                820.0,
                600.0,
                55.0,
                27.0,
                true,
                ICE,
                0,
            );
        }
        c.text(
            "A / Enter   Пауза        B / Esc   Выход",
            900.0,
            820.0,
            645.0,
            55.0,
            22.0,
            true,
            WHITE,
            2,
        );
    }

    fn menu(&self, c: &Canvas) {
        let t = self.clock;
        hoop(c, 1240.0, 371.0, 63.0, t, false, 0.6);
        hoop(c, 1155.0, 415.0, 204.0, t, false, 1.0);
        ship(
            c,
            1095.0,
            546.0 + 8.0 * (2.3 * t).sin(),
            2.65,
            -0.25 + 0.03 * t.sin(),
            t,
        );
        c.poly(
            &[(0.0, 0.0), (871.0, 0.0), (647.0, 900.0), (0.0, 900.0)],
            0x36081735,
        );
        c.poly(
            &[(0.0, 0.0), (842.0, 0.0), (618.0, 900.0), (0.0, 900.0)],
            0xee08142e,
        );
        let (sub, title, button) = match self.phase {
            Phase::Title => ("ГОНКА НА ВРЕМЯ", "HELIOS", "Начать полёт"),
            Phase::Paused => ("HELIOS", "ПАУЗА", "Продолжить"),
            _ => (
                if self.record {
                    "НОВЫЙ РЕКОРД"
                } else {
                    "HELIOS"
                },
                "ФИНИШ",
                "Ещё раз",
            ),
        };
        for i in 0..3 {
            let x = 95.0 + i as f32 * 16.0;
            c.poly(
                &[
                    (x, 210.0),
                    (x + 11.0, 187.0),
                    (x + 21.0, 187.0),
                    (x + 10.0, 210.0),
                ],
                GOLD,
            );
        }
        c.text(sub, 171.0, 175.0, 480.0, 46.0, 23.0, true, GOLD, 0);
        c.text(title, 84.0, 218.0, 650.0, 164.0, 127.0, true, WHITE, 0);
        let (one, two) = if self.phase == Phase::Title {
            (
                "Пролети через кольца за 60 секунд.".to_owned(),
                "Голубое кольцо — ты на курсе.".to_owned(),
            )
        } else {
            (
                format!(
                    "Очки   {}      Кольца   {} из {}",
                    self.score,
                    self.hits,
                    self.course.len()
                ),
                if self.phase == Phase::Paused {
                    format!("Осталось   {} с", (DURATION - self.time).ceil())
                } else {
                    format!("Рекорд   {}", self.best)
                },
            )
        };
        c.text(&one, 97.0, 401.0, 600.0, 47.0, 29.0, false, WHITE, 0);
        c.text(&two, 97.0, 448.0, 600.0, 47.0, 29.0, false, WHITE, 0);
        c.poly(
            &[
                (99.0, 636.0),
                (117.0, 558.0),
                (541.0, 558.0),
                (523.0, 636.0),
            ],
            GOLD,
        );
        c.text(button, 124.0, 558.0, 250.0, 78.0, 29.0, true, NAVY, 1);
        c.text("A / Enter", 376.0, 558.0, 135.0, 78.0, 22.0, true, NAVY, 1);
        c.text(
            "Стрелки или левый стик — полёт",
            98.0,
            686.0,
            555.0,
            43.0,
            24.0,
            false,
            WHITE,
            0,
        );
        c.text(
            "B / Esc — выход",
            98.0,
            730.0,
            500.0,
            43.0,
            24.0,
            false,
            0xffb6c7e6,
            0,
        );
    }
}

fn fade(color: u32, alpha: f32) -> u32 {
    (color & 0xffffff) | ((((color >> 24) as f32 * alpha.clamp(0.0, 1.0)) as u32) << 24)
}

fn sky(c: &Canvas, t: f32, x: f32) {
    c.gradient(0.0, 0.0, 1600.0, 254.0, 0xff041334, 0xff4c4d89);
    c.gradient(0.0, 253.0, 1600.0, 183.0, 0xff4c4d89, 0xffff976c);
    c.gradient(0.0, 435.0, 1600.0, 465.0, 0xffffae73, 0xff101c45);
    for i in 0..44 {
        let px = ((37 + i * 317) % 1600) as f32 - x * 0.025;
        let py = (i * i * 43 % 275) as f32;
        c.disc(px, py, if i % 6 == 0 { 1.9 } else { 1.1 }, 0xaffff7df);
    }
    let sun = 1220.0 - x * 0.05;
    for r in [285.0, 196.0, 138.0, 108.0] {
        c.disc(sun, 352.0, r, 0x20ffad51);
    }
    c.disc(sun, 352.0, 93.0, 0xffffe9ae);
    for i in 0..5 {
        let y = 362.0 + (i * i * 4) as f32;
        c.line(
            sun - 96.0,
            y,
            sun + 96.0,
            y,
            2.0 + i as f32 * 1.5,
            0x65fa805e,
        );
    }
    // Cumulus silhouettes with distant sunlit edges and parallax.
    for (j, col) in [0xffb16a80, 0xff655988, 0xff343e71, 0xff182958]
        .iter()
        .enumerate()
    {
        let depth = j as f32;
        let mut band = [(0.0, 0.0); 99];
        for (i, p) in band[..97].iter_mut().enumerate() {
            let px = i as f32 * 16.7;
            let u = px + x * (0.04 + 0.055 * depth) + depth * 98.0;
            let wave = (u * 0.013 + depth).sin().abs().sqrt() * 55.0
                + (u * 0.037).cos().abs().sqrt() * 20.0
                + (u * 0.006).sin() * 36.0;
            let edge = ((px - 800.0) / 800.0).powi(2);
            *p = (
                px,
                534.0 + depth * 110.0 - edge * 156.0 - wave * (1.0 + 0.3 * depth),
            );
        }
        band[97] = (1604.0, 904.0);
        band[98] = (0.0, 904.0);
        c.poly(&band, 0x56ffe4bc);
        for p in &mut band[..97] {
            p.1 += 4.0;
        }
        c.poly(&band, *col);
    }
    for i in 0..22 {
        let n = i as f32;
        let s = (t * 0.55 + n * 0.453).fract().powi(2);
        let dx = (290.0 + (n * 0.351).fract() * 980.0) * if i % 2 == 0 { -1.0 } else { 1.0 };
        let dy = 120.0 + (n * 0.271).fract() * 730.0;
        c.line(
            800.0 + dx * s,
            380.0 + dy * s,
            800.0 + dx * s * 1.08,
            380.0 + dy * s * 1.08,
            2.0,
            fade(0x9ffff5de, s),
        );
    }
}

fn hoop(c: &Canvas, x: f32, y: f32, r: f32, t: f32, lit: bool, a: f32) {
    let (rim, core) = if lit {
        (0xff13dcec, ICE)
    } else {
        (0xfffc7a19, 0xffffefa1)
    };
    c.ring(x, y, r, r * 0.24, fade(rim, a * 0.28));
    c.ring(x, y, r, r * 0.145, fade(0xff502f53, a));
    c.ring(x, y, r, r * 0.112, fade(rim, a));
    c.ring(x, y, r, r * 0.052, fade(core, a));
    if r > 40.0 {
        for i in 0..4 {
            let (u, v) = (t * 0.55 + i as f32 * TAU * 0.25).sin_cos();
            let (px, py) = (x + r * u, y + r * v);
            let (hx, hy) = (r * v * 0.14, -r * u * 0.14);
            c.line(
                px - hx,
                py - hy,
                px + hx,
                py + hy,
                r * 0.16,
                fade(0xff493252, a),
            );
            c.line(px - hx, py - hy, px + hx, py + hy, r * 0.064, fade(core, a));
        }
    }
}

fn ship(c: &Canvas, x: f32, y: f32, s: f32, roll: f32, t: f32) {
    let (sr, cr) = roll.sin_cos();
    let draw = |side: f32, color: u32, pts: &[(f32, f32)]| {
        let mut buf = [(0.0, 0.0); 8];
        for (&(a, b), p) in pts.iter().zip(&mut buf) {
            *p = (
                x + s * (a * side * cr - b * sr),
                y + s * (a * side * sr + b * cr),
            );
        }
        c.poly(&buf[..pts.len()], color);
    };
    for side in [-1.0, 1.0] {
        let p = |col, pts: &[(f32, f32)]| draw(side, col, pts);
        let tail = 127.0 + (t * 31.0 + side).sin() * 9.0;
        p(
            0x6520ceff,
            &[(12., 18.), (37., 18.), (64., tail), (35., tail - 15.)],
        );
        p(
            0xc984f6ff,
            &[
                (16., 18.),
                (34., 18.),
                (45., tail * 0.72),
                (29., tail * 0.5),
            ],
        );
        p(WHITE, &[(18., 19.), (32., 19.), (31., 64.)]);
        p(
            0xff221a35,
            &[(8., -24.), (102., 14.), (106., 25.), (23., 21.), (8., 29.)],
        );
        p(
            0xffef3025,
            &[(9., -29.), (101., 13.), (101., 19.), (25., 14.)],
        );
        p(
            0xffff9759,
            &[(12., -29.), (90., 6.), (100., 13.), (12., -20.)],
        );
        p(
            0xfffff2d2,
            &[(49., -13.), (67., -5.), (78., 18.), (64., 16.)],
        );
        p(
            0xffa9102c,
            &[(92., 13.), (109., -8.), (106., 24.), (97., 18.)],
        );
        p(0xffffab61, &[(92., 13.), (109., -8.), (98., 14.)]);
        p(
            0xff881935,
            &[(10., 2.), (29., -37.), (34., -38.), (33., 16.), (11., 20.)],
        );
        p(
            0xffff5938,
            &[(12., 0.), (30., -37.), (30., -20.), (23., 12.)],
        );
        p(
            0xff302139,
            &[
                (9., 2.),
                (33., 3.),
                (40., 19.),
                (33., 26.),
                (14., 25.),
                (9., 17.),
            ],
        );
        p(0xff697392, &[(13., 6.), (30., 6.), (35., 13.), (12., 13.)]);
        p(ICE, &[(14., 15.), (34., 15.), (33., 22.), (16., 22.)]);
        p(WHITE, &[(17., 16.), (31., 16.), (30., 20.), (18., 20.)]);
    }
    let body = |col, pts: &[(f32, f32)]| draw(1.0, col, pts);
    body(
        0xff4c1732,
        &[
            (0., -54.),
            (14., -13.),
            (15., 16.),
            (0., 30.),
            (-15., 16.),
            (-14., -13.),
        ],
    );
    body(
        0xffff542b,
        &[
            (0., -54.),
            (12., -17.),
            (12., 5.),
            (0., 18.),
            (-12., 5.),
            (-12., -17.),
        ],
    );
    body(0xffaf1c33, &[(0., -45.), (0., 20.), (12., 5.), (11., -15.)]);
    body(
        WHITE,
        &[
            (-4., -42.),
            (0., -54.),
            (4., -42.),
            (4., 13.),
            (0., 18.),
            (-4., 13.),
        ],
    );
    body(
        0xff16264a,
        &[(0., -40.), (8., -23.), (7., -11.), (-7., -11.), (-8., -23.)],
    );
    body(ICE, &[(0., -37.), (5., -23.), (-6., -21.)]);
    body(0xffffae5e, &[(-13., 7.), (0., 15.), (13., 7.), (0., 22.)]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pause_is_idempotent_and_freezes_flight() {
        let mut h = Helios::new();
        h.pause();
        assert_eq!(h.phase, Phase::Title);
        h.action();
        h.tick(0.5, 1.0, -1.0);
        assert!(h.x > 0.0 && h.y < 0.0);
        let before = (h.time, h.x, h.y);
        h.pause();
        h.pause();
        h.tick(30.0, 0.0, 0.0);
        assert_eq!(before, (h.time, h.x, h.y));
        h.action();
        assert_eq!(h.phase, Phase::Flight);
    }

    #[test]
    fn crossing_credited_once_and_miss_breaks_combo() {
        let mut h = Helios::new();
        h.action();
        h.tick(2.15, 0.0, 0.0);
        assert_eq!((h.hits, h.score, h.streak), (1, 100, 1));
        h.tick(2.0, 0.0, 0.0);
        assert_eq!((h.next, h.hits, h.score, h.streak), (2, 1, 100, 0));
    }

    #[test]
    fn course_reachable_combo_capped_and_replay_resets() {
        let mut h = Helios::new();
        h.action();
        for i in 0..h.course.len() {
            let g = h.course[i];
            let d = (g.x - h.x).hypot(g.y - h.y);
            assert!(d < SPEED * (g.t - h.time - 0.1));
            h.x = g.x;
            h.y = g.y;
            h.tick(g.t - h.time + 0.001, 0.0, 0.0);
        }
        h.tick(60.0, 0.0, 0.0);
        assert_eq!(h.phase, Phase::Finish);
        assert_eq!(h.hits, h.course.len());
        let best = 500 * h.hits as u32 - 1000;
        assert_eq!(h.score, best);
        h.pause();
        h.action();
        assert_eq!((h.time, h.hits, h.score, h.best), (0.0, 0, 0, best));
    }
}
