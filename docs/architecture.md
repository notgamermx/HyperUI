# Initial architecture

## Layers

- Application shell (app.rs): owns the event loop and top-level window lifecycle.
- Configuration (config.rs): loads typed settings and provides defaults.
- Platform (platform/): isolates operating-system-specific integration.
- Renderer (renderer/): owns the rendering boundary; no graphics API is committed yet.
- Feature modules (modules/): future dock, launcher, widgets, wallpaper, and media controls.
- Motion core (crates/hyper-motion): pure Rust scalar spring solver, independent of the shell and Windows APIs.

## Motion core

The first reusable crate models a damped second-order system using closed-form
transitions for underdamped, critically damped, and overdamped behavior. A
retarget operation preserves the current position and velocity. The crate
accepts elapsed time rather than assuming a fixed frame rate.

The motion crate does not own a clock, event loop, renderer, or platform
integration. The shell or future animation scheduler is responsible for
deciding when to sample and advance motion.

## Initial milestone

The bootstrap opens a native window, loads configuration defaults,
initializes structured logging, and exposes clean module boundaries. It is
not yet a desktop shell replacement and does not modify Explorer, the taskbar,
wallpaper, or system settings.

## Planned milestones

1. Bootstrap: native window lifecycle, configuration, logging, and module boundaries.
2. Motion and UI primitives: animation scheduling, layout, input routing, and reusable components.
3. Rendering: select and integrate the Windows rendering backend; validate frame pacing and resize behavior.
4. Desktop modules: implement individual features behind independent interfaces.
5. Persistence and polish: settings UI, safe migration, diagnostics, packaging, and update flow.

Graphics API selection is intentionally deferred until the rendering milestone
so it can be evaluated against actual UI requirements and Windows compatibility
targets.
