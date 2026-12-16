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
| Display-change reveal without activation | **suspect**: only `window.activate_window()` found — probe on apollo pending | `show()` only (no focus call) |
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

Pending: build on apollo (MSVC), spike tray alive, launch Vanquish,
force display change, check fg stays `VANQUISH`. The `activate_window()`
call on the reveal path is the expected failure point.
