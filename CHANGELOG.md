# Changelog

## 0.1.9 — Liquid-Glass Wave Arch, Pinning & Context Menus, Obsidian-Cobalt Palette

- **Sculpted liquid-glass wave bar & wavy panels**: Upgraded the bar to a flowing sinusoidal center wave arch (`WaveArch` / `liquid_wave_bar`) cradling 3D glass bubble orbs with icon-sampled bottom-rim refraction glows, floating hover tooltip pills, auto-scaled golden CPU sparkline, and organic S-curve wavy frosted-glass panels (`liquid_wavy_panel`).
- **Taskbar & Start pinning + right-click context menus**: Added persistent `pinned_taskbar` and `pinned_start` configuration with first-run seeding, right-click dock context menus (`ActiveOverlay::DockMenu` with Focus, Open / Open new window, browser Incognito/InPrivate/Private shortcuts, Pin/Unpin, Open file location, and Close window), and right-click context menus + scrollable `ALL APPS` grid in Start.
- **Refined obsidian-cobalt color palette**: Replaced heavy dark charcoal and clashing neon tones with airy obsidian-cobalt glass gradients, ice-tinted frosted cards, royal violet accents (`#7C5CFF` / `#8F6BFF`), champagne-amber gold (`#F2BE54`), and clean non-muddy Quick Settings status tiles.
- **Zero-idle-CPU & GPU icon caching**: Sleeps the 60 Hz animation timer when springs settle, caches icon tints once at load time (`CachedIcon`), draws directly from the D2D GPU bitmap cache (`draw_cached_icon`), and fixes overlay-switch host window resizing in `--showcase` mode.

## 0.1.8 — Curved Liquid-Glass Bar, Redesigned Panels & Showcase Mode

- **Curved floating liquid-glass bar**: Unified single capsule with a smooth raised center dock bump (`BarBump` / `liquid_bar`), circular glass dock orbs with golden Start glyph, active window halo rings, narrow-screen dock capping, recessed CPU sparkline and Now Playing wells, and a right-aligned date/time pill.
- **Redesigned Quick Settings, Home & Start panels**:
  - **Quick Settings**: 2×2 tinted status tiles (Wi-Fi, Bluetooth, Audio, Power), warm-gold Brightness and accent Volume pill sliders, 2×4 round quick toggles, and a battery-ring footer with Lock, Settings, and Power.
  - **Home**: Greeting/date header with CPU chip, media card with animated waveform, transport controls, seek bar, and timestamps, focus timer with `5 min` / `15 min` / `Focus 25` presets, `Stash` / `To do` / `Windows` tabs, and a date tile with CPU/RAM/Uptime stats.
  - **Start**: Glass search pill with inline calculator, `PINNED` and `ALL APPS` 4-column tile grids, and a user profile footer.
- **Animated `--showcase` mode**: Added a non-persistent demo choreography (`--showcase`) that runs in trial mode and cycles through dock magnification, Quick Settings sliders, Home tabs, Start search/calculator, and a Light mode preview.
- **Responsiveness & glass refinements**: Moved `ShellExecuteW` app and URI launches onto background STA threads, guarded `wnd_proc` borrows with `try_borrow` / `try_borrow_mut` to prevent re-entrancy panics, and refined translucent Acrylic/Mica glass opacity (`30%`–`100%`).

## 0.1.7 — Consistent HyperUI App Icon Across All Window Classes

- **Removed `IDI_APPLICATION` fallback**: Eliminated the generic Windows default icon fallback so HyperUI consistently displays its embedded custom icon.
- **Unified window class & tray icons**: Applied the HyperUI application icon across the main shell host window, AppBar window, and system tray.

## 0.1.6 — Non-Blocking MTA Background Poller Hotfix

- **Fixed "Not Responding" startup & runtime freeze**: Moved all WinRT (`Windows.Devices.Radios`, GSMTC media info & album art) and WMI brightness queries off the STA UI thread onto a dedicated COM Multithreaded Apartment (`COINIT_MULTITHREADED`) background worker thread, eliminating the WinRT STA `.get()` deadlock.
- **Instant async media & radio actions**: Media play/pause/next/prev/seek and Wi-Fi/Bluetooth toggle calls now execute asynchronously on MTA worker threads so the UI message loop never stalls.

## 0.1.5 — Wi-Fi/Bluetooth Control Center, Brightness, Pill Toggles & Vivid Accents

- **Native Wi-Fi & Bluetooth toggles**: Control Windows Wi-Fi and Bluetooth radios directly via WinRT (`Windows.Devices.Radios`) from Quick Settings and the new **Settings → System** tab, with live bar status (dimmed + red slash when Wi-Fi is off).
- **Redesigned Quick Settings Control Center**: New 3×2 Quick Action Tiles grid (**Wi-Fi**, **Bluetooth**, **Airplane**, **Night Light**, **Theme**, **Focus**), unified **Volume + Screen Brightness** sliders card, live battery pill, and **Sleep / Lock / Win Settings / Quit** power row.
- **Upgraded Settings UI**: Modern pill toggle switches for boolean options, accented badge chips for cycle settings, and a new **System** tab with one-click deep links to Windows Network, Bluetooth, Display/Night Light, and Sound settings.
- **Vivid accent color extraction**: Added HSV saturation/brightness floor (`ensure_vivid_accent`) so dark or grey wallpapers never produce muddy low-contrast accents.
- **Media tab polish**: Fixed empty-artist subtitle fallback when playing browser media.

## 0.1.4 — AppBar Space, Album Art, Real Media Seek & DWM Blur

- **Windows AppBar space reservation**: Registers a native `SHAppBarMessage` AppBar so maximized windows (Spotify, browsers, editors) stop cleanly above HyperUI instead of being covered by the bar.
- **Album art & real song progress**: Fetches and decodes GSMTC session thumbnails via WIC into rounded/circular album art across the Media tab, Dashboard card, and center pill, paired with real `MM:SS` current/total timestamps and click-to-seek playback scrubbing.
- **Real Windows 11 DWM glass blur & clearer popups**: Activates `apply_glass_backdrop` (hardware Acrylic/Mica blur) behind active overlays and darkens popup surfaces so underlying text never bleeds through.
- **Working Auto-hide Bar & Clipboard History button**: Spring-animated edge auto-hide with cursor reveal and click-through when hidden, plus a dedicated Clipboard History pill button on the bar controlled by Settings → Islands.
- **Reliable keyboard focus & sticky Restore Taskbar**: Requests Windows keyboard focus when opening overlays (`Alt + Space`, `Ctrl + Shift + V`, `Ctrl + Shift + Tab`) so typing immediately goes to HyperUI; **Restore Taskbar** now persists in normal mode and toggles cleanly between Restore/Hide.
- **Quick Tasks CRUD, Focus Timer alert & user initial**: Add and delete Quick Tasks inline, hear a Windows notification chime + visual banner when the Focus Timer finishes, and see your real Windows username and initial in the Dashboard profile card.

## 0.1.3 — Spring Animations & Interactive Controls

- Smooth Direct2D spring open/close animations (slide, scale, and group opacity fade) for all overlays, including synchronized DWM thumbnail fades in the Window Switcher.
- Dock icon hover lift & magnification with neighbor proximity wave, plus spring-sliding active tab indicators in Home and Settings.
- New Settings → Appearance toggles for **Overlay Spring Motion** and **Dock Hover Lift & Tabs** (persisted in `config.toml`).
- Continuous click-and-drag volume sliders with thumb handles on both the center bar pill and Quick Settings.
- Mouse-wheel volume adjustment (`±4%` per notch with auto-unmute) over the Status pill, Center pill, and Quick Settings.
- Middle-click on any running dock app icon to close its window cleanly (`WM_CLOSE`).
- Native Win32 icon extraction and wallpaper accent sampling via C++ helper (`hyperui-win32`).

## 0.1.2 — Tabbed Settings & Customization

- New 4-tab Settings panel (`General`, `Appearance`, `Islands`, `Shortcuts`) with `Reset Defaults`, `Restore Taskbar`, and `Quit` controls.
- Accent color presets (6 themes) with live color swatch and adjustable glass opacity (`50%`–`100%`).
- Clock format (`12-Hour` / `24-Hour`), optional seconds, optional date under clock, Focus Timer duration stepper, and Start with Windows (`HKCU\...\Run`) toggle.
- Per-island visibility toggles (Running Apps Dock, Switcher button, Clipboard button, Central Morphing Pill, System Telemetry) and live global hotkey toggle.

## 0.1.1 — Clean-Room Edition

- Complete from-scratch Rust implementation of HyperUI across five original crates (`hyperui-anim`, `hyperui-theme`, `hyperui-render`, `hyperui-win32`, `hyperui-app`).
- Floating glass bar with running apps, live DWM thumbnails, clock/date, and system telemetry (CPU, RAM, disk, network).
- Central morphing pill and expandable Home panel (media controls, timer/focus, to-do list, calendar, stash).
- Start menu & fuzzy app launcher with inline calculator.
- Live Alt+Tab window switcher and Win+V clipboard history overlay.
- Quick Settings panel, persistent TOML settings, system tray integration, and safe `--try` / `--restore` / `--quit` CLI modes.
- Relicense under MIT with zero third-party shell code dependencies.
