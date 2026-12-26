# Initial architecture

## Layers

- Application shell (app.rs): owns the event loop and top-level window lifecycle.
- Configuration (config.rs): loads typed settings and provides defaults.
- Platform (platform/): isolates operating-system-specific integration.
- Renderer (renderer/): owns the rendering boundary; no graphics API is committed yet.
- Feature modules (modules/): future dock, launcher, widgets, wallpaper, and media controls.

## Initial milestone

The bootstrap should open a native window, load configuration defaults, initialize structured logging, and expose clean module boundaries. It is not yet a desktop shell replacement and does not modify Explorer, the taskbar, wallpaper, or system settings.

## Planned milestones

1. Bootstrap: native window lifecycle, configuration, logging, and module boundaries.
2. Rendering: select and integrate the Windows rendering backend; validate frame pacing and resize behavior.
3. UI primitives: layout, input routing, animation clock, and reusable components.
4. Desktop modules: implement individual features behind independent interfaces.
5. Persistence and polish: settings UI, safe migration, diagnostics, packaging, and update flow.

Graphics API selection is intentionally deferred until the rendering milestone so it can be evaluated against the actual UI requirements and Windows compatibility targets.
