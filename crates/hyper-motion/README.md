# hyper-motion

An independent, framework-agnostic spring-motion foundation for HyperUI.

## Features

- Closed-form damped spring response for underdamped, critically damped, and overdamped motion.
- Retargeting that preserves the current position and velocity.
- Frame-rate-independent stepping using elapsed time in seconds.
- Explicit validation for invalid physical parameters and time steps.
- No platform, windowing, renderer, or third-party dependencies.

## Quick start

```rust
use hyper_motion::{Spring, SpringConfig};

let config = SpringConfig::new(15.0, 0.78);
let mut spring = Spring::new(0.0, 100.0, config)?;

spring.advance(1.0 / 60.0)?;

// Retarget without resetting the in-flight position or velocity.
spring.set_target(24.0)?;
spring.advance(1.0 / 60.0)?;
# Ok::<(), hyper_motion::SpringError>(())
```

The angular frequency is measured in radians per second. The damping ratio
selects the response regime: values below one oscillate, one is critically
damped, and values above one are overdamped.

## Validation

Run from the repository root:

```powershell
cargo test -p hyper-motion
cargo clippy -p hyper-motion --all-targets -- -D warnings
```

## Project status

Version 0.1.0 is the initial motion-core milestone. It exposes a scalar
solver; vector channels, animation timelines, motion tokens, and renderer
integration are future work.
