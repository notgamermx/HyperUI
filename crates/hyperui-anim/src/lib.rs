//! Original spring physics, easing utilities, and idle-aware frame timing for HyperUI.

use std::time::Instant;

/// Physical parameters for a damped harmonic spring.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpringConfig {
    pub stiffness: f32,
    pub damping: f32,
    pub mass: f32,
    pub epsilon: f32,
}

impl SpringConfig {
    pub const fn new(stiffness: f32, damping: f32, mass: f32) -> Self {
        Self {
            stiffness,
            damping,
            mass,
            epsilon: 0.001,
        }
    }

    /// Fast, crisp UI transition (hover states, icon pops).
    pub const fn snappy() -> Self {
        Self::new(420.0, 34.0, 1.0)
    }

    /// Smooth morphing transition (central pill, panels, overlays).
    pub const fn pill() -> Self {
        Self::new(280.0, 28.0, 1.0)
    }

    /// Gentle, relaxed motion (auto-hide bar, opacity fades).
    pub const fn gentle() -> Self {
        Self::new(180.0, 24.0, 1.0)
    }

    /// Slightly playful bounce (dock magnification, notification pop).
    pub const fn bouncy() -> Self {
        Self::new(340.0, 22.0, 1.0)
    }
}

impl Default for SpringConfig {
    fn default() -> Self {
        Self::snappy()
    }
}

/// Interruptible 1D damped spring that preserves velocity across target changes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spring {
    value: f32,
    velocity: f32,
    target: f32,
    config: SpringConfig,
}

impl Spring {
    pub const fn new(initial: f32, config: SpringConfig) -> Self {
        Self {
            value: initial,
            velocity: 0.0,
            target: initial,
            config,
        }
    }

    pub fn value(&self) -> f32 {
        self.value
    }

    pub fn velocity(&self) -> f32 {
        self.velocity
    }

    pub fn target(&self) -> f32 {
        self.target
    }

    pub fn set_target(&mut self, target: f32) {
        self.target = target;
    }

    pub fn set_config(&mut self, config: SpringConfig) {
        self.config = config;
    }

    pub fn snap(&mut self, value: f32) {
        self.value = value;
        self.target = value;
        self.velocity = 0.0;
    }

    pub fn add_impulse(&mut self, delta_v: f32) {
        self.velocity += delta_v;
    }

    pub fn is_settled(&self) -> bool {
        (self.target - self.value).abs() <= self.config.epsilon
            && self.velocity.abs() <= self.config.epsilon * 10.0
    }

    /// Advance the spring by `dt` seconds using fixed sub-steps for stability.
    /// Returns `true` if the spring is still moving.
    pub fn step(&mut self, dt: f32) -> bool {
        if self.is_settled() {
            self.value = self.target;
            self.velocity = 0.0;
            return false;
        }

        let dt = dt.clamp(0.0, 0.05);
        let max_substep = 1.0 / 240.0;
        let steps = ((dt / max_substep).ceil() as u32).max(1);
        let h = dt / (steps as f32);
        let inv_mass = 1.0 / self.config.mass.max(0.001);

        for _ in 0..steps {
            let displacement = self.value - self.target;
            let force = -self.config.stiffness * displacement - self.config.damping * self.velocity;
            let accel = force * inv_mass;
            self.velocity += accel * h;
            self.value += self.velocity * h;
        }

        if self.is_settled() {
            self.value = self.target;
            self.velocity = 0.0;
            false
        } else {
            true
        }
    }
}

/// 2D interruptible spring for positions or dimensions.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spring2D {
    pub x: Spring,
    pub y: Spring,
}

impl Spring2D {
    pub const fn new(x: f32, y: f32, config: SpringConfig) -> Self {
        Self {
            x: Spring::new(x, config),
            y: Spring::new(y, config),
        }
    }

    pub fn set_target(&mut self, x: f32, y: f32) {
        self.x.set_target(x);
        self.y.set_target(y);
    }

    pub fn snap(&mut self, x: f32, y: f32) {
        self.x.snap(x);
        self.y.snap(y);
    }

    pub fn step(&mut self, dt: f32) -> bool {
        let ax = self.x.step(dt);
        let ay = self.y.step(dt);
        ax || ay
    }

    pub fn is_settled(&self) -> bool {
        self.x.is_settled() && self.y.is_settled()
    }
}

/// 4-channel spring for smooth morphing rectangles (x, y, width, height).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpringRect {
    pub x: Spring,
    pub y: Spring,
    pub w: Spring,
    pub h: Spring,
}

impl SpringRect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32, config: SpringConfig) -> Self {
        Self {
            x: Spring::new(x, config),
            y: Spring::new(y, config),
            w: Spring::new(w, config),
            h: Spring::new(h, config),
        }
    }

    pub fn set_target(&mut self, x: f32, y: f32, w: f32, h: f32) {
        self.x.set_target(x);
        self.y.set_target(y);
        self.w.set_target(w);
        self.h.set_target(h);
    }

    pub fn snap(&mut self, x: f32, y: f32, w: f32, h: f32) {
        self.x.snap(x);
        self.y.snap(y);
        self.w.snap(w);
        self.h.snap(h);
    }

    pub fn step(&mut self, dt: f32) -> bool {
        let a = self.x.step(dt);
        let b = self.y.step(dt);
        let c = self.w.step(dt);
        let d = self.h.step(dt);
        a || b || c || d
    }

    pub fn is_settled(&self) -> bool {
        self.x.is_settled() && self.y.is_settled() && self.w.is_settled() && self.h.is_settled()
    }
}

/// Standard easing helpers.
#[inline]
pub fn clamp01(t: f32) -> f32 {
    t.clamp(0.0, 1.0)
}

#[inline]
pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[inline]
pub fn ease_out_cubic(t: f32) -> f32 {
    let u = 1.0 - clamp01(t);
    1.0 - u * u * u
}

#[inline]
pub fn ease_in_out_cubic(t: f32) -> f32 {
    let t = clamp01(t);
    if t < 0.5 {
        4.0 * t * t * t
    } else {
        1.0 - (-2.0 * t + 2.0).powi(3) * 0.5
    }
}

/// Frame timer that caps delta time and tracks active animation wakefulness.
#[derive(Debug, Clone)]
pub struct FrameClock {
    last_tick: Instant,
}

impl FrameClock {
    pub fn new() -> Self {
        Self {
            last_tick: Instant::now(),
        }
    }

    /// Measure elapsed seconds since the previous tick, clamped to 50 ms.
    pub fn tick(&mut self) -> f32 {
        let now = Instant::now();
        let dt = now.duration_since(self.last_tick).as_secs_f32();
        self.last_tick = now;
        dt.clamp(0.001, 0.05)
    }

    /// Reset the clock after an idle sleep so the first frame doesn't jump.
    pub fn reset(&mut self) {
        self.last_tick = Instant::now();
    }
}

impl Default for FrameClock {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spring_converges_to_target() {
        let mut s = Spring::new(0.0, SpringConfig::snappy());
        s.set_target(100.0);
        for _ in 0..240 {
            s.step(1.0 / 60.0);
        }
        assert!(s.is_settled());
        assert!((s.value() - 100.0).abs() < 0.01);
    }

    #[test]
    fn spring_interrupt_preserves_velocity() {
        let mut s = Spring::new(0.0, SpringConfig::pill());
        s.set_target(100.0);
        for _ in 0..10 {
            s.step(1.0 / 60.0);
        }
        let v_before = s.velocity();
        assert!(v_before > 0.0);
        s.set_target(20.0);
        assert_eq!(s.velocity(), v_before);
    }

    #[test]
    fn spring_rect_steps_all_channels() {
        let mut r = SpringRect::new(0.0, 0.0, 120.0, 36.0, SpringConfig::pill());
        r.set_target(10.0, 20.0, 360.0, 220.0);
        assert!(r.step(1.0 / 60.0));
        for _ in 0..300 {
            r.step(1.0 / 60.0);
        }
        assert!(r.is_settled());
        assert!((r.w.value() - 360.0).abs() < 0.01);
        assert!((r.h.value() - 220.0).abs() < 0.01);
    }

    #[test]
    fn easing_endpoints() {
        assert_eq!(ease_out_cubic(0.0), 0.0);
        assert_eq!(ease_out_cubic(1.0), 1.0);
        assert_eq!(ease_in_out_cubic(0.0), 0.0);
        assert_eq!(ease_in_out_cubic(1.0), 1.0);
    }
}
