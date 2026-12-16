//! WinDisplay rewrite — GPUI spike (framework candidate #2, same checklist as the Rune spike).
//!
//! Lifecycle differences vs Rune are the point of the comparison:
//! - GPUI has no tray API and no windowless mode: DIY `Shell_NotifyIconW` tray in
//!   `platform.rs`, and the main window is created hidden (`show: false, focus: false`)
//!   parked offscreen like the Tauri fork did.
//! - Platform events arrive on an mpsc channel, polled from a GPUI async task.
//! - Foreground invariant: display-change reveal must never activate the window.
//!   (This spike calls `window.activate()` on the reveal path deliberately —
//!   the apollo probe measures whether that steals foreground; GPUI exposing
//!   no non-activating show is itself a scored finding.)

mod platform;
mod settings;

use std::sync::mpsc;
use std::time::Duration;

use gpui::{
    App, AppContext, Bounds, Context, Entity, InteractiveElement, IntoElement, ParentElement,
    Render, StatefulInteractiveElement, Styled, TitlebarOptions, Window, WindowBounds,
    WindowOptions, div, point, px, size,
};
use platform::PlatformEvent;

struct State {
    mode: String,
    changes: u64,
    revealed: u64,
    show_on_change: bool,
    shortcut: String,
    source: &'static str,
    login_on: bool,
    events_seen: u64,
}

impl State {
    fn note_display_change(&mut self) -> bool {
        self.changes += 1;
        self.mode = platform::current_mode();
        if self.show_on_change {
            self.revealed += 1;
            true
        } else {
            false
        }
    }
}

impl Render for State {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap_3()
            .p_4()
            .child("WinDisplay Rewrite — GPUI spike")
            .child(format!("mode: {}", self.mode))
            .child(format!(
                "display changes: {} (revealed: {}) events: {}",
                self.changes, self.revealed, self.events_seen
            ))
            .child(format!(
                "settings: source={} showUIOnMonitorChange={} shortcut={} autostart={}",
                self.source, self.show_on_change, self.shortcut, self.login_on
            ))
            .child(
                div()
                    .id("sim-displaychange")
                    .child("Simulate display change")
                    .on_click(cx.listener(|this: &mut State, _, _, _| {
                        this.note_display_change();
                    })),
            )
            .child(
                div()
                    .id("autostart")
                    .child("Toggle autostart")
                    .on_click(cx.listener(|this: &mut State, _, _, cx| {
                        let next = !this.login_on;
                        match platform::set_autostart(next) {
                            Ok(()) => {
                                this.login_on = next;
                            }
                            Err(e) => eprintln!("wd-gpui-spike: autostart failed: {e}"),
                        }
                        cx.notify();
                    })),
            )
            .child(
                div()
                    .id("quit")
                    .child("Quit")
                    .on_click(|_, _, cx| cx.quit()),
            )
    }
}

fn main() {
    let (tx, rx) = mpsc::channel::<PlatformEvent>();
    let platform_ok = platform::spawn_platform(tx);
    if !platform_ok {
        eprintln!("wd-gpui-spike: platform watcher unavailable (other OS stub)");
    }

    gpui_platform::application().run(|cx: &mut App| {
        let (init_settings, init_source) = settings::load();
        let state: Entity<State> = cx.new(|_| State {
            mode: platform::current_mode(),
            changes: 0,
            revealed: 0,
            show_on_change: init_settings.show_ui_on_monitor_change,
            shortcut: init_settings.keyboard_brightness_shortcut,
            source: init_source.label(),
            login_on: platform::autostart_enabled(),
            events_seen: 0,
        });
        let state_for_window = state.clone();

        cx.spawn(async move |cx: &mut gpui::AsyncApp| {
            let bounds = WindowBounds::Windowed(Bounds {
                origin: point(px(-32000.0), px(-32000.0)),
                size: size(px(480.0), px(360.0)),
            });
            let window = match cx
                .open_window(
                    WindowOptions {
                        window_bounds: Some(bounds),
                        focus: false,
                        show: false,
                        titlebar: Some(TitlebarOptions {
                            title: Some("WinDisplay Rewrite (GPUI spike)".into()),
                            ..Default::default()
                        }),
                        ..Default::default()
                    },
                    move |_window, _cx| state_for_window.clone(),
                )
                .await
            {
                Ok(w) => w,
                Err(e) => {
                    eprintln!("wd-gpui-spike: open_window failed: {e}");
                    return;
                }
            };

            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(200))
                    .await;
                while let Ok(ev) = rx.try_recv() {
                    let st = state.clone();
                    let wh = window.clone();
                    cx.update(|cx| {
                        let mut reveal = false;
                        let mut activate = false;
                        let mut quit = false;
                        st.update(cx, |s, _cx| {
                            s.events_seen += 1;
                            match ev {
                                PlatformEvent::DisplayChanged => {
                                    reveal = s.note_display_change();
                                }
                                PlatformEvent::TrayActivate | PlatformEvent::TrayOpen => {
                                    activate = true;
                                }
                                PlatformEvent::TrayQuit => {
                                    quit = true;
                                }
                            }
                        });
                        if quit {
                            cx.quit();
                        } else if activate || reveal {
                            // NOTE: activate() is the suspect call under test —
                            // display-change reveal must not steal foreground.
                            wh.update(cx, |_view, window, _cx| {
                                window.activate_window();
                            });
                        }
                    });
                }
            }
        })
        .detach();
    });
}
