//! Frame-rate-independent scalar spring motion for HyperUI.
//!
//! The solver evaluates the closed-form response of a damped second-order
//! system. Retargeting changes the destination without resetting position or
//! velocity, so an in-flight animation remains continuous.

use std::fmt;

const MAX_ANGULAR_FREQUENCY: f64 = 10_000.0;
const MAX_DAMPING_RATIO: f64 = 1_000.0;
const CRITICAL_BAND: f64 = 1.0e-8;

/// Physical parameters for a unit-mass damped spring.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpringConfig {
    /// Undamped angular frequency in radians per second.
    pub angular_frequency: f64,
    /// Dimensionless damping ratio: below 1 oscillates, 1 is critical,
    /// and above 1 approaches the target without oscillation.
    pub damping_ratio: f64,
}

impl SpringConfig {
    pub const fn new(angular_frequency: f64, damping_ratio: f64) -> Self {
        Self { angular_frequency, damping_ratio }
    }

    pub fn validate(self) -> Result<Self, SpringError> {
        if !self.angular_frequency.is_finite()
            || self.angular_frequency <= 0.0
            || self.angular_frequency > MAX_ANGULAR_FREQUENCY
            || !self.damping_ratio.is_finite()
            || self.damping_ratio < 0.0
            || self.damping_ratio > MAX_DAMPING_RATIO
        {
            return Err(SpringError::InvalidConfiguration);
        }
        Ok(self)
    }
}

impl Default for SpringConfig {
    fn default() -> Self {
        Self::new(16.0, 0.85)
    }
}

/// Position and instantaneous velocity of a spring channel.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SpringState {
    pub position: f64,
    pub velocity: f64,
}

impl SpringState {
    pub const fn new(position: f64, velocity: f64) -> Self {
        Self { position, velocity }
    }
}

/// Errors returned by spring configuration and stepping operations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpringError {
    InvalidConfiguration,
    InvalidTarget,
    InvalidDeltaTime,
}

impl fmt::Display for SpringError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidConfiguration => write!(f, "spring configuration is outside supported bounds"),
            Self::InvalidTarget => write!(f, "spring target must be finite"),
            Self::InvalidDeltaTime => write!(f, "delta time must be finite and non-negative"),
        }
    }
}

impl std::error::Error for SpringError {}

/// A scalar spring with a mutable destination.
///
/// Changing the target preserves the current position and velocity.
/// Advancing accepts elapsed seconds and uses a closed-form transition rather
/// than frame-dependent numerical stepping.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spring {
    config: SpringConfig,
    state: SpringState,
    target: f64,
}

impl Spring {
    pub fn new(
        initial_position: f64,
        target: f64,
        config: SpringConfig,
    ) -> Result<Self, SpringError> {
        if !initial_position.is_finite() || !target.is_finite() {
            return Err(SpringError::InvalidTarget);
        }
        Ok(Self {
            config: config.validate()?,
            state: SpringState::new(initial_position, 0.0),
            target,
        })
    }

    pub const fn state(&self) -> SpringState {
        self.state
    }

    pub const fn target(&self) -> f64 {
        self.target
    }

    pub const fn config(&self) -> SpringConfig {
        self.config
    }

    /// Change the destination while retaining the current position and momentum.
    pub fn set_target(&mut self, target: f64) -> Result<(), SpringError> {
        if !target.is_finite() {
            return Err(SpringError::InvalidTarget);
        }
        self.target = target;
        Ok(())
    }

    /// Replace the current state and destination without animating.
    pub fn snap_to(&mut self, value: f64) -> Result<(), SpringError> {
        if !value.is_finite() {
            return Err(SpringError::InvalidTarget);
        }
        self.target = value;
        self.state = SpringState::new(value, 0.0);
        Ok(())
    }

    /// Advance by elapsed seconds and return the updated state.
    pub fn advance(&mut self, delta_seconds: f64) -> Result<SpringState, SpringError> {
        if !delta_seconds.is_finite() || delta_seconds < 0.0 {
            return Err(SpringError::InvalidDeltaTime);
        }
        if delta_seconds == 0.0 {
            return Ok(self.state);
        }

        let omega = self.config.angular_frequency;
        let zeta = self.config.damping_ratio;
        let displacement = self.state.position - self.target;
        let velocity = self.state.velocity;

        let (next_displacement, next_velocity) =
            if (zeta - 1.0).abs() <= CRITICAL_BAND {
                critical_response(displacement, velocity, omega, delta_seconds)
            } else if zeta < 1.0 {
                oscillating_response(displacement, velocity, omega, zeta, delta_seconds)
            } else {
                non_oscillating_response(displacement, velocity, omega, zeta, delta_seconds)
            };

        let position = self.target + next_displacement;
        if !position.is_finite() || !next_velocity.is_finite() {
            return Err(SpringError::InvalidConfiguration);
        }

        self.state = SpringState::new(position, next_velocity);
        Ok(self.state)
    }

    /// Whether both positional and velocity errors are within caller tolerances.
    pub fn is_settled(&self, position_tolerance: f64, velocity_tolerance: f64) -> bool {
        position_tolerance.is_finite()
            && velocity_tolerance.is_finite()
            && position_tolerance >= 0.0
            && velocity_tolerance >= 0.0
            && (self.state.position - self.target).abs() <= position_tolerance
            && self.state.velocity.abs() <= velocity_tolerance
    }
}

fn critical_response(x: f64, v: f64, omega: f64, time: f64) -> (f64, f64) {
    let coefficient = v + omega * x;
    let envelope = (-omega * time).exp();
    let position_term = x + coefficient * time;
    (
        position_term * envelope,
        (coefficient - omega * position_term) * envelope,
    )
}

fn oscillating_response(
    x: f64,
    v: f64,
    omega: f64,
    damping: f64,
    time: f64,
) -> (f64, f64) {
    let decay = damping * omega;
    let frequency = omega * (1.0 - damping * damping).sqrt();
    let sine_coefficient = (v + decay * x) / frequency;
    let angle = frequency * time;
    let (sine, cosine) = angle.sin_cos();
    let envelope = (-decay * time).exp();

    let position = envelope * (x * cosine + sine_coefficient * sine);
    let velocity = envelope
        * ((-decay * x + sine_coefficient * frequency) * cosine
            + (-decay * sine_coefficient - x * frequency) * sine);
    (position, velocity)
}

fn non_oscillating_response(
    x: f64,
    v: f64,
    omega: f64,
    damping: f64,
    time: f64,
) -> (f64, f64) {
    let root = (damping * damping - 1.0).sqrt();
    // This form avoids subtracting nearly equal values for large damping.
    let slow_rate = -omega / (damping + root);
    let fast_rate = -omega * (damping + root);
    let slow_weight = (v - fast_rate * x) / (slow_rate - fast_rate);
    let fast_weight = x - slow_weight;
    let slow_term = slow_weight * (slow_rate * time).exp();
    let fast_term = fast_weight * (fast_rate * time).exp();

    (
        slow_term + fast_term,
        slow_rate * slow_term + fast_rate * fast_term,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(left: f64, right: f64, tolerance: f64) {
        assert!((left - right).abs() <= tolerance, "{left} != {right}");
    }

    #[test]
    fn all_damping_regimes_move_toward_the_destination() {
        for damping in [0.35, 1.0, 2.5] {
            let mut spring = Spring::new(0.0, 1.0, SpringConfig::new(14.0, damping)).unwrap();
            for _ in 0..600 {
                spring.advance(1.0 / 120.0).unwrap();
            }
            close(spring.state().position, 1.0, 1.0e-5);
            assert!(spring.state().velocity.abs() < 1.0e-5);
        }
    }

    #[test]
    fn elapsed_time_is_independent_of_step_partition() {
        let config = SpringConfig::new(11.0, 0.72);
        let mut single = Spring::new(-3.0, 8.0, config).unwrap();
        let mut partitioned = single;
        single.advance(0.8).unwrap();
        for _ in 0..80 {
            partitioned.advance(0.01).unwrap();
        }
        close(single.state().position, partitioned.state().position, 1.0e-10);
        close(single.state().velocity, partitioned.state().velocity, 1.0e-10);
    }

    #[test]
    fn retargeting_keeps_position_and_velocity() {
        let mut spring = Spring::new(0.0, 100.0, SpringConfig::new(15.0, 0.7)).unwrap();
        spring.advance(0.12).unwrap();
        let before = spring.state();
        spring.set_target(25.0).unwrap();
        assert_eq!(spring.state(), before);
        spring.advance(0.0).unwrap();
        assert_eq!(spring.state(), before);
    }

    #[test]
    fn snapping_clears_velocity() {
        let mut spring = Spring::new(0.0, 10.0, SpringConfig::default()).unwrap();
        spring.advance(0.1).unwrap();
        spring.snap_to(4.0).unwrap();
        assert_eq!(spring.state(), SpringState::new(4.0, 0.0));
        assert_eq!(spring.target(), 4.0);
    }

    #[test]
    fn invalid_inputs_are_rejected() {
        assert_eq!(
            Spring::new(0.0, 1.0, SpringConfig::new(0.0, 1.0)).unwrap_err(),
            SpringError::InvalidConfiguration
        );
        let mut spring = Spring::new(0.0, 1.0, SpringConfig::default()).unwrap();
        assert_eq!(spring.advance(-0.1).unwrap_err(), SpringError::InvalidDeltaTime);
        assert_eq!(spring.set_target(f64::NAN).unwrap_err(), SpringError::InvalidTarget);
    }

    #[test]
    fn zero_delta_does_not_change_state() {
        let mut spring = Spring::new(2.0, 9.0, SpringConfig::default()).unwrap();
        let before = spring.state();
        assert_eq!(spring.advance(0.0).unwrap(), before);
    }
}
