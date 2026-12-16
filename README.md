# windisplay-gpui-spike — GPUI framework spike

Ground-up WinDisplay replacement spike, framework candidate #2: **GPUI**
(Zed) 0.3.0 + `gpui_platform` 0.3.0 from crates.io. Same checklist as the
Rune spike (`remusa/windisplay-rewrite`). Plan:
homelab `docs/plans/windisplay-rewrite-plan.md`.

## Run

```sh
cargo run            # needs nightly (rust-toolchain.toml); GPUI macros use unstable features
cargo test           # settings legacy-fallback tests
```

Windows: MSVC toolchain. CI builds windows + macos on every push.

## Scorecard (plan checklist, vs Rune spike)

| Item | GPUI spike | Rune spike (for comparison) |
|---|---|---|
| Tray icon + menu | DIY: manual `Shell_NotifyIconW` + `TrackPopupMenu` in `platform.rs` (Windows only, stub elsewhere) | built-in `App::tray` all platforms |
| Parked window | created hidden+unfocused offscreen (`show:false, focus:false`) | `windowless()` + tray |
| Tray-click popup at tray rect | not yet: reveal activates window in place; tray rect anchoring TBD | tray rect exposed; anchoring TBD |
| `WM_DISPLAYCHANGE` watcher | implemented (Windows), same message-window pattern | implemented (Windows) |
| Display-change reveal without activation | **FAIL (measured)** | apollo probe: forced 800x600 switch flipped fg to `WinDisplay Rewrite (GPUI spike)` within 1s and it stayed there across both switches. `window.activate_window()` is the only reveal API found. Rune spike under identical stimulus never took fg. |
| DPI awareness | framework-handled? | framework-handled? |
| Single-instance | not implemented (no GPUI API; DIY named mutex needed) | built-in `rune::single_instance` |
| Autostart | DIY `HKCU\Run` registry (windows), stub elsewhere | built-in `rune::login_item` |
| Legacy settings fallback read | implemented + unit tests (shared code with Rune spike) | implemented + unit tests |
| Headless render/test | `cargo test` logic tests only; no `--snap` CLI equivalent found | `--snap` PNG + `--tree` + `Runtime` tests |
| Toolchain | **nightly required** (gpui-macros unstable features) | stable 1.99.1 pin |
| Binary size (debug) | 50MB macOS | 217MB macOS / 101MB Windows |
| Build entry | `gpui_platform::application()` (separate crate) | `rune = { git rev }` + patch block |
| CI | windows+macos (this repo) | windows+macos green |

## Apollo foreground probe

Done 2026-12-15: MSVC build on apollo green (nightly auto-installed).
Forced `ChangeDisplaySettingsEx(800x600)` (rc=0) + restore with Vanquish
foreground: fg flipped to the spike window within 1s and persisted —
the `activate_window()` reveal path steals foreground, same failure
class as Tauri fork.1. Game stayed non-iconic (borderless tolerates
activation loss; exclusive titles device-lost from this).
