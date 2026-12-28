# Contributing to HyperUI

Thank you for considering a contribution to HyperUI. Bug fixes, reproducible bug reports, performance improvements, accessibility work, UI polish, tests, and documentation improvements are all useful.

Please read this guide before submitting a change. By participating, you agree to follow the [Code of Conduct](CODE_OF_CONDUCT.md).

## Before you start

- Check existing [issues](https://github.com/notgamermx/HyperUI/issues) and pull requests to avoid duplicated work.
- For a substantial change, open an issue first to discuss the intended behavior and implementation.
- Keep pull requests focused. Smaller changes are easier to review, test, and maintain.

## Development environment

HyperUI is a native Windows application. Development currently targets:

- Windows 11 (x64)
- Stable Rust with the 2021 edition
- `x86_64-pc-windows-msvc` Rust target
- Visual Studio C++ Build Tools / MSVC
- A compatible Windows SDK

## Set up the project

Fork the repository, then clone your fork:

```powershell
git clone https://github.com/<your-account>/HyperUI.git
cd HyperUI
```

Add the upstream repository:

```powershell
git remote add upstream https://github.com/notgamermx/HyperUI.git
```

Build and run in safe trial mode:

```powershell
cargo build --workspace
cargo run -p hyperui -- --try
```

The `--try` mode is the preferred way to test UI and system integration changes because it is designed to keep the native Windows taskbar visible.

## Workspace map

| Crate | Area |
|---|---|
| `crates/hyperui-anim` | Animation, spring dynamics, easing, and frame timing |
| `crates/hyperui-theme` | Colors, themes, wallpaper accents, and geometry |
| `crates/hyperui-render` | Direct2D/DirectWrite rendering and DWM integration |
| `crates/hyperui-win32` | Win32 APIs and native Windows functionality |
| `crates/hyperui-app` | Main application, state, configuration, and views |

Try to place changes in the crate that owns the relevant responsibility. Avoid adding unrelated dependencies or coupling otherwise independent crates.

## Code quality

Before submitting, run:

```powershell
cargo fmt --all -- --check
cargo test --workspace
cargo build --workspace
```

Please also:

- Follow the existing Rust style and naming conventions.
- Prefer clear, maintainable code over unnecessary abstraction.
- Handle errors explicitly; avoid silently swallowing failures.
- Keep Windows-specific behavior isolated in the appropriate integration layer.
- Update tests and documentation when behavior or configuration changes.
- Do not commit credentials, tokens, personal data, generated build output, or unrelated files.

## Pull request checklist

A good pull request should:

1. Explain the problem and why the change is needed.
2. Describe the implementation and any user-visible behavior changes.
3. Link related issues where applicable.
4. Include test results and note any checks you could not run.
5. Include screenshots or a short recording for visual, layout, or animation changes.
6. Mention Windows version and relevant hardware details for platform-specific fixes.
7. Update relevant documentation.

Keep each pull request focused on one logical change. Be prepared to revise the implementation in response to review feedback.

## Bug reports

When reporting a bug, include:

- HyperUI version or commit.
- Windows edition and build.
- Clear steps to reproduce.
- Expected behavior and actual behavior.
- Relevant logs, screenshots, or a short recording.
- Whether the issue also occurs in `--try` mode.

Remove personal information, access tokens, and other secrets before attaching diagnostic output.

## Licensing

By submitting a contribution, you agree that it will be distributed under the repository's [MIT License](LICENSE). You retain the copyright to your contribution while granting the permissions described by that license.

## Community standards

All contributors are expected to follow the [Code of Conduct](CODE_OF_CONDUCT.md). For security-sensitive reports, do not open a public issue; follow [SECURITY.md](SECURITY.md).
