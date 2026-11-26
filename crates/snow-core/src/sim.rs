//! Snow simulation: flakes with parallax depth, sway, wind and drifts.

use crate::config::Config;

/// Monitor rectangle in virtual-screen coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Monitor {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FlakeKind {
    /// Soft round flake.
    Soft,
    /// Six-arm crystal sprite, `variant` picks the pattern.
    Crystal { variant: u8 },
    /// Rare large blurred foreground flake.
    Big,
}

#[derive(Clone, Debug)]
pub struct Flake {
    pub x: f32,
    pub y: f32,
    /// Depth 0.15 (far, slow, dim) .. 1.0 (near, fast, bright).
    pub z: f32,
    /// Radius in px (already scaled by the size preset).
    pub r: f32,
    /// Base vertical speed, px/s (before the global speed preset).
    pub vy: f32,
    /// Sway state: horizontal oscillation.
    pub phase: f32,
    pub sway_freq: f32,
    pub sway_amp: f32,
    pub kind: FlakeKind,
}

/// Accumulated snow (a heightmap strip along a monitor's bottom edge).
#[derive(Clone, Debug)]
pub struct Drift {
    /// Left edge of the strip in virtual coordinates.
    pub x0: i32,
    pub cell_w: f32,
    /// Heights per cell, px.
    pub cells: Vec<f32>,
    pub max_h: f32,
}

impl Drift {
    pub fn new(m: &Monitor, cell_w: f32, max_h: f32) -> Self {
        let n = ((m.w as f32 / cell_w).ceil() as usize).max(1);
        Self {
            x0: m.x,
            cell_w,
            cells: vec![0.0; n],
            max_h,
        }
    }

    fn cell_of(&self, x: f32) -> Option<usize> {
        let i = ((x - self.x0 as f32) / self.cell_w).floor();
        if i >= 0.0 && (i as usize) < self.cells.len() {
            Some(i as usize)
        } else {
            None
        }
    }

    /// Pile snow at the bottom edge near `x`.
    pub fn deposit(&mut self, x: f32, amount: f32) {
        if let Some(i) = self.cell_of(x) {
            let h = &mut self.cells[i];
            *h = (*h + amount).min(self.max_h);
        }
    }

    /// Snow height under `x` (linear blend between cell centers).
    pub fn height_at(&self, x: f32) -> f32 {
        if (x - self.x0 as f32) < 0.0 || x >= self.x0 as f32 + self.cells.len() as f32 * self.cell_w
        {
            return 0.0;
        }
        let fi = (x - self.x0 as f32) / self.cell_w;
        let i = fi.floor() as usize;
        if i + 1 >= self.cells.len() {
            return self.cells[i];
        }
        let t = fi - i as f32;
        self.cells[i] * (1.0 - t) + self.cells[i + 1] * t
    }

    /// Smooth neighbours + melting. `dt` in seconds.
    pub fn soften(&mut self, dt: f32) {
        let n = self.cells.len();
        if n < 2 {
            if let Some(h) = self.cells.first_mut() {
                *h = (*h - 0.25 * dt).max(0.0);
            }
            return;
        }
        for i in 0..n {
            let l = self.cells[i.saturating_sub(1)];
            let r = self.cells[(i + 1).min(n - 1)];
            let c = self.cells[i];
            let target = (l + r) * 0.5;
            let mut h = c + (target - c) * (0.35 * dt).min(1.0);
            h = (h - 0.22 * dt).max(0.0);
            self.cells[i] = h;
        }
    }

    pub fn peak(&self) -> f32 {
        self.cells.iter().cloned().fold(0.0, f32::max)
    }

    pub fn is_empty(&self) -> bool {
        self.cells.iter().all(|h| *h <= 0.0)
    }
}

/// Tiny deterministic RNG (xorshift64*), so tests are stable.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed.max(1))
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// Uniform [0, 1).
    pub fn f32(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }

    pub fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.f32()
    }
}

/// The snow engine: owns flakes and drifts, steps physics.
pub struct Engine {
    rng: Rng,
    cfg: Config,
    monitors: Vec<Monitor>,
    drifts: Vec<Drift>,
    flakes: Vec<Flake>,
    /// Virtual-screen union bounds.
    vx0: i32,
    vy0: i32,
    vw: i32,
    vh: i32,
    spawn_total_w: f32,
    smooth_timer: f32,
    drift_cell_w: f32,
}

const MARGIN: f32 = 60.0;

impl Engine {
    pub fn new(seed: u64, monitors: Vec<Monitor>, cfg: Config) -> Self {
        let monitors = if monitors.is_empty() {
            vec![Monitor {
                x: 0,
                y: 0,
                w: 1920,
                h: 1080,
            }]
        } else {
            monitors
        };
        let vx0 = monitors.iter().map(|m| m.x).min().unwrap_or(0);
        let vy0 = monitors.iter().map(|m| m.y).min().unwrap_or(0);
        let vx1 = monitors.iter().map(|m| m.x + m.w).max().unwrap_or(1920);
        let vy1 = monitors.iter().map(|m| m.y + m.h).max().unwrap_or(1080);
        let drift_cell_w = 6.0;
        let drifts = monitors
            .iter()
            .map(|m| Drift::new(m, drift_cell_w, 30.0))
            .collect();
        let spawn_total_w = monitors.iter().map(|m| m.w as f32).sum::<f32>().max(1.0);
        let mut eng = Self {
            rng: Rng::new(seed),
            cfg,
            monitors,
            drifts,
            flakes: Vec::new(),
            vx0,
            vy0,
            vw: vx1 - vx0,
            vh: vy1 - vy0,
            spawn_total_w,
            smooth_timer: 0.0,
            drift_cell_w,
        };
        // Prefill so the screen is snowing from the very first frame.
        let target = eng.cfg.target_count();
        for _ in 0..target {
            let mut f = eng.spawn_flake();
            f.y = eng.rng.range(eng.vy0 as f32 - 20.0, eng.vy1_f() - 10.0);
            eng.flakes.push(f);
        }
        eng
    }

    fn vy1_f(&self) -> f32 {
        self.vy0 as f32 + self.vh as f32
    }

    pub fn config(&self) -> &Config {
        &self.cfg
    }

    pub fn set_config(&mut self, cfg: Config) {
        let target = cfg.target_count();
        self.cfg = cfg;
        self.flakes.truncate(target);
    }

    pub fn flakes(&self) -> &[Flake] {
        &self.flakes
    }

    pub fn monitors(&self) -> &[Monitor] {
        &self.monitors
    }

    /// Swap the monitor layout (screen plugged/unplugged, resolution change).
    /// Flakes are reset and repopulated on the next step.
    pub fn set_monitors(&mut self, monitors: Vec<Monitor>) {
        if monitors.is_empty() {
            return;
        }
        let vx0 = monitors.iter().map(|m| m.x).min().unwrap_or(0);
        let vy0 = monitors.iter().map(|m| m.y).min().unwrap_or(0);
        let vx1 = monitors.iter().map(|m| m.x + m.w).max().unwrap_or(1920);
        let vy1 = monitors.iter().map(|m| m.y + m.h).max().unwrap_or(1080);
        self.drifts = monitors
            .iter()
            .map(|m| Drift::new(m, self.drift_cell_w, 30.0))
            .collect();
        self.spawn_total_w = monitors.iter().map(|m| m.w as f32).sum::<f32>().max(1.0);
        self.monitors = monitors;
        self.vx0 = vx0;
        self.vy0 = vy0;
        self.vw = vx1 - vx0;
        self.vh = vy1 - vy0;
        self.flakes.clear();
    }

    pub fn drifts(&self) -> &[Drift] {
        &self.drifts
    }

    pub fn drift_cell_w(&self) -> f32 {
        self.drift_cell_w
    }

    pub fn virtual_bounds(&self) -> (i32, i32, i32, i32) {
        (self.vx0, self.vy0, self.vw, self.vh)
    }

    /// Monitor whose x-range contains `x` (falls back to None over gaps).
    fn monitor_at(&self, x: f32) -> Option<&Monitor> {
        self.monitors
            .iter()
            .find(|m| x >= m.x as f32 && x < (m.x + m.w) as f32)
    }

    /// Bottom edge where a flake at `x` lands (monitor bottom minus drift).
    fn landing_y(&self, x: f32) -> f32 {
        let bottom = match self.monitor_at(x) {
            Some(m) => (m.y + m.h) as f32,
            None => self.vy1_f(),
        };
        if self.cfg.drifts {
            for d in &self.drifts {
                let h = d.height_at(x);
                if h > 0.0 {
                    return bottom - h;
                }
            }
        }
        bottom
    }

    fn spawn_flake(&mut self) -> Flake {
        let cfg = &self.cfg;
        let size_mult = cfg.size_mult();
        // Pick a monitor weighted by width, then a spot on it.
        let mut pick = self.rng.f32() * self.spawn_total_w;
        let mut mon = &self.monitors[0];
        for m in &self.monitors {
            if pick < m.w as f32 {
                mon = m;
                break;
            }
            pick -= m.w as f32;
        }
        let x = mon.x as f32 + self.rng.range(0.0, mon.w as f32);

        let roll_big = cfg.big_flakes && self.rng.f32() < 0.05;
        let roll_cry = !roll_big && cfg.crystals && self.rng.f32() < 0.16;

        let (z, r, kind) = if roll_big {
            let z = self.rng.range(0.85, 1.0);
            (
                z,
                self.rng.range(16.0, 27.0) * size_mult,
                FlakeKind::Big,
            )
        } else if roll_cry {
            let z = self.rng.range(0.45, 0.95);
            (
                z,
                self.rng.range(4.5, 9.0) * size_mult,
                FlakeKind::Crystal {
                    variant: (self.rng.f32() * 6.0) as u8,
                },
            )
        } else {
            // More far flakes than near ones.
            let z = 0.15 + 0.8 * self.rng.f32().powf(1.35);
            (
                z,
                (1.7 + 4.8 * z) * size_mult,
                FlakeKind::Soft,
            )
        };
        let speed_k = if matches!(kind, FlakeKind::Big) {
            1.25
        } else {
            1.0
        };
        let vy = (28.0 + 80.0 * z) * (0.7 + 0.06 * r).clamp(0.7, 2.4) * speed_k;
        Flake {
            x,
            y: self.vy0 as f32 - self.rng.range(10.0, 80.0),
            z,
            r,
            vy,
            phase: self.rng.range(0.0, std::f32::consts::TAU),
            sway_freq: self.rng.range(0.5, 2.1),
            sway_amp: 5.0 + 14.0 * z,
            kind,
        }
    }

    /// Advance the simulation by `dt` seconds.
    pub fn step(&mut self, dt: f32) {
        let dt = dt.clamp(0.0, 0.1);
        let target = self.cfg.target_count();
        let wind = self.cfg.wind_px();
        let speed = self.cfg.speed_mult();

        let vx0 = self.vx0 as f32 - MARGIN;
        let vx1 = self.vx0 as f32 + self.vw as f32 + MARGIN;

        let mut landed: Vec<(usize, f32, f32)> = Vec::new(); // (drift idx, x, amount)
        for f in &mut self.flakes {
            f.y += f.vy * speed * dt;
            f.phase += f.sway_freq * dt;
            f.x += wind * (0.35 + 0.65 * f.z) * dt;
            f.x += f.sway_amp * f.sway_freq * f.phase.cos() * dt;
            if f.x < vx0 {
                f.x += self.vw as f32 + 2.0 * MARGIN;
            } else if f.x > vx1 {
                f.x -= self.vw as f32 + 2.0 * MARGIN;
            }
        }

        // Remove flakes that landed or fell out.
        let cfg_drifts = self.cfg.drifts;
        let mut i = 0;
        while i < self.flakes.len() {
            let f = &self.flakes[i];
            let land = self.landing_y(f.x);
            let out = f.y + f.r >= land || f.y - f.r > self.vy1_f() + MARGIN;
            if out {
                if cfg_drifts && f.kind != FlakeKind::Big && f.z <= 0.8 {
                    // Find the drift that covers this x.
                    for (di, _) in self.drifts.iter().enumerate() {
                        let m = &self.monitors[di];
                        if f.x >= m.x as f32 && f.x < (m.x + m.w) as f32 {
                            landed.push((di, f.x, 0.35 + 0.12 * f.r));
                            break;
                        }
                    }
                }
                let last = self.flakes.len() - 1;
                self.flakes.swap(i, last);
                self.flakes.pop();
            } else {
                i += 1;
            }
        }
        for (di, x, amount) in landed {
            self.drifts[di].deposit(x, amount);
        }

        // Keep the population at the preset level (refill after deaths so the
        // invariant `len == target` holds between steps; extras pop one/frame).
        while self.flakes.len() < target {
            let f = self.spawn_flake();
            self.flakes.push(f);
        }
        if self.flakes.len() > target {
            self.flakes.pop();
        }

        // Drift softening a few times per second.
        self.smooth_timer += dt;
        if self.smooth_timer >= 0.25 {
            self.smooth_timer = 0.0;
            for d in &mut self.drifts {
                d.soften(0.25);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::*;

    fn engine_1080p(cfg: Config) -> Engine {
        Engine::new(
            42,
            vec![Monitor {
                x: 0,
                y: 0,
                w: 1920,
                h: 1080,
            }],
            cfg,
        )
    }

    fn step_seconds(eng: &mut Engine, secs: f32) {
        let dt = 1.0 / 30.0;
        let n = (secs / dt) as usize;
        for _ in 0..n {
            eng.step(dt);
        }
    }

    #[test]
    fn population_reaches_target_and_stays_in_bounds() {
        let mut eng = engine_1080p(Config::default());
        let target = eng.config().target_count();
        step_seconds(&mut eng, 3.0);
        assert_eq!(eng.flakes().len(), target);
        let (vx0, vy0, vw, vh) = eng.virtual_bounds();
        for f in eng.flakes() {
            assert!(f.x >= (vx0 - 70) as f32 && f.x <= (vx0 + vw + 70) as f32);
            assert!(f.y > (vy0 - 120) as f32);
            assert!(f.y < (vy0 + vh + 70) as f32, "flake stuck below screen");
            assert!(f.r > 0.0);
            assert!(f.z >= 0.15 && f.z <= 1.0);
        }
    }

    #[test]
    fn same_seed_same_snow() {
        let cfg = Config::default();
        let mut a = engine_1080p(cfg.clone());
        let mut b = engine_1080p(cfg);
        step_seconds(&mut a, 2.0);
        step_seconds(&mut b, 2.0);
        let fa = a.flakes();
        let fb = b.flakes();
        assert_eq!(fa.len(), fb.len());
        for (x, y) in fa.iter().zip(fb.iter()) {
            assert!((x.x - y.x).abs() < 1e-4);
            assert!((x.y - y.y).abs() < 1e-4);
        }
    }

    #[test]
    fn speed_preset_changes_fall() {
        let mk = |s: Speed| {
            engine_1080p(Config {
                speed: s,
                ..Config::default()
            })
        };
        let mut slow = mk(Speed::Slow);
        let mut fast = mk(Speed::Fast);
        step_seconds(&mut slow, 2.0);
        step_seconds(&mut fast, 2.0);
        let mean = |e: &Engine| e.flakes().iter().map(|f| f.y).sum::<f32>() / e.flakes().len() as f32;
        assert!(mean(&fast) > mean(&slow), "fast={} slow={}", mean(&fast), mean(&slow));
    }

    #[test]
    fn wind_preset_drifts_snow() {
        let mk = |w: Wind| {
            engine_1080p(Config {
                wind: w,
                ..Config::default()
            })
        };
        let mut calm = mk(Wind::Calm);
        let mut storm = mk(Wind::Storm);
        step_seconds(&mut calm, 3.0);
        step_seconds(&mut storm, 3.0);
        let mean = |e: &Engine| e.flakes().iter().map(|f| f.x).sum::<f32>() / e.flakes().len() as f32;
        assert!(mean(&storm) > mean(&calm), "storm={} calm={}", mean(&storm), mean(&calm));
    }

    #[test]
    fn drifts_grow_melt_and_cap() {
        // Grow: heavy snow on a small screen piles up fast.
        let mut eng = engine_1080p(Config {
            density: Density::Heavy,
            drifts: true,
            ..Config::default()
        });
        step_seconds(&mut eng, 8.0);
        let peak = eng.drifts()[0].peak();
        assert!(peak > 1.0, "drift did not grow, peak={peak}");

        // Cap: height never exceeds max.
        assert!(peak <= 30.0 + 1e-3);

        // Melt: soften reduces everything to zero eventually.
        let mut d = Drift::new(
            &Monitor {
                x: 0,
                y: 0,
                w: 192,
                h: 108,
            },
            6.0,
            30.0,
        );
        d.deposit(50.0, 30.0);
        assert!(d.height_at(50.0) > 0.0);
        for _ in 0..4000 {
            d.soften(0.25);
        }
        assert!(d.is_empty(), "drift should melt away");
    }

    #[test]
    fn respawn_keeps_density_with_drifts_on() {
        // Flakes keep dying at the bottom; population must recover.
        let mut eng = engine_1080p(Config {
            density: Density::Normal,
            drifts: true,
            speed: Speed::Fast,
            ..Config::default()
        });
        step_seconds(&mut eng, 12.0);
        assert_eq!(eng.flakes().len(), eng.config().target_count());
    }

    #[test]
    fn shrinking_preset_thins_snow() {
        let mut eng = engine_1080p(Config {
            density: Density::Heavy,
            ..Config::default()
        });
        step_seconds(&mut eng, 1.0);
        assert_eq!(eng.flakes().len(), 900);
        eng.set_config(Config {
            density: Density::Sparse,
            ..Config::default()
        });
        eng.step(1.0 / 30.0);
        assert!(eng.flakes().len() <= 150);
    }

    #[test]
    fn big_flakes_and_crystals_appear_when_enabled() {
        let mut eng = engine_1080p(Config {
            density: Density::Heavy,
            crystals: true,
            big_flakes: true,
            drifts: false,
            ..Config::default()
        });
        step_seconds(&mut eng, 3.0);
        let has_big = eng.flakes().iter().any(|f| f.kind == FlakeKind::Big);
        let has_cry = eng
            .flakes()
            .iter()
            .any(|f| matches!(f.kind, FlakeKind::Crystal { .. }));
        assert!(has_big, "no big flake spawned");
        assert!(has_cry, "no crystal spawned");
    }

    #[test]
    fn multi_monitor_spawns_on_both() {
        let mut eng = Engine::new(
            7,
            vec![
                Monitor {
                    x: 0,
                    y: 0,
                    w: 1920,
                    h: 1080,
                },
                Monitor {
                    x: 1920,
                    y: 0,
                    w: 1920,
                    h: 1080,
                },
            ],
            Config {
                density: Density::Heavy,
                ..Config::default()
            },
        );
        step_seconds(&mut eng, 2.0);
        let left = eng.flakes().iter().filter(|f| f.x < 1920.0).count();
        let right = eng.flakes().iter().filter(|f| f.x >= 1920.0).count();
        assert!(left > 100 && right > 100, "left={left} right={right}");
    }
}
