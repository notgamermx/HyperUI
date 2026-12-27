# HyperUI Independence Rewrite

## Objective

Make HyperUI an independently implemented Windows desktop shell. Preserve HyperUI's product goals and user-facing behavior, but replace inherited implementation code rather than hiding its origin through renaming.

This work is performed on `independence/clean-room-rewrite`. The `main` branch remains untouched until the rewrite is reviewed and validated.

## Current dependency audit

The current workspace still has direct Smooth-derived crate identities and path dependencies:

- `smooth-motion` — `crates/motion`
- `smooth-shapes` — `crates/shapes`
- `smooth-compose` — `crates/compose`
- `smooth-core` — `crates/core`
- `smooth-platform` — `crates/platform`
- Smooth-derived shell structure and resources remain in `crates/shell`

The root workspace metadata, shell build script, icon/manifest resource names, README, changelog, architecture documentation, lockfile, and third-party notices also contain inherited identity or attribution.

## Rewrite rules

1. Do not mechanically rename inherited source and call it independent.
2. Reimplement each subsystem from its public behavior and documented Windows APIs, using independently authored source.
3. Keep GPL-3.0-only for HyperUI-owned application code unless the project owner explicitly changes that decision.
4. Preserve upstream copyright, license texts, and notices for any source that remains derived from Smooth.
5. Remove a third-party notice only after the corresponding derived files have been replaced or removed and the result has been reviewed.
6. Keep Windows API usage documented and avoid undocumented shell injection or system-file modification.

## Work sequence

- [ ] Inventory every Smooth-derived source file and dependency edge.
- [ ] Define HyperUI-owned crate boundaries and public interfaces.
- [ ] Replace motion and geometry primitives with independently authored implementations and tests.
- [ ] Replace platform-independent shell state, settings, and layout logic.
- [ ] Replace the Windows platform integration layer.
- [ ] Replace the compositor/rendering layer and shell entry point.
- [ ] Replace inherited icons, manifests, build metadata, and resource references.
- [ ] Regenerate Cargo.lock and update CI/release workflows.
- [ ] Rewrite README, architecture, changelog, and notices to describe the actual independent implementation.
- [ ] Run formatting, tests, clippy, and Windows release builds; inspect the complete diff before merging.

## Completion criteria

HyperUI is independent only when no Smooth-derived source remains, no Smooth crate is a build dependency, all resource/build references are HyperUI-owned, the project builds and tests from a clean checkout, and legal notices accurately describe the remaining third-party material.
