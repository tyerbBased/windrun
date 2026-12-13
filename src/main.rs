#![windows_subsystem = "windows"]

mod ai;
mod chats;
mod config;
mod gemini;
mod i18n;
mod index;
mod matcher;
mod math;
mod modes;
mod platform;
mod ui;

use gpui::{
    App, Bounds, WindowBackgroundAppearance, WindowBounds, WindowKind, WindowOptions, prelude::*,
    px, size,
};
use std::sync::mpsc::channel;

fn main() {
    if platform::already_running() {
        return;
    }
    let config = config::load();
    let theme = platform::Theme::read();
    let entries = index::load_or_build();
    let (tx, rx) = channel();

    if config.register_autorun {
        platform::register_autorun();
    }

    gpui_platform::application().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(720.), px(480.)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_background: if theme.blur {
                WindowBackgroundAppearance::Blurred
            } else {
                WindowBackgroundAppearance::Opaque
            },
            kind: WindowKind::PopUp,
            titlebar: None,
            focus: true,
            show: false,
            is_resizable: false,
            is_minimizable: false,
            is_movable: false,
            ..Default::default()
        };

        cx.open_window(options, move |window, cx| {
            let focus = cx.focus_handle();
            focus.focus(window, cx);
            let app = cx.new(|_| ui::WindRun::new(focus, entries.clone(), config.clone(), theme, tx.clone()));
            platform::init(window);
            app.update(cx, |this, cx| this.start_events(cx, rx));
            app
        })
        .detach_and_log_err(cx);

        platform::hide_window();
        cx.activate(false);
    });
}
