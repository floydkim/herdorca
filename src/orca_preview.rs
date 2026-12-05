use crate::{control, core_bin, hc::Core, mods, terminal::TerminalView};
use anyhow::{Result, bail};
use gpui::*;
use std::{path::PathBuf, time::Duration};

struct PreviewLayout {
    terminal: Entity<TerminalView>,
    sidebar: bool,
}

impl PreviewLayout {
    fn toggle_layout(&mut self, cx: &mut Context<Self>) {
        self.sidebar = !self.sidebar;
        cx.notify();
    }
}

impl Render for PreviewLayout {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let controls = div()
            .flex_shrink_0()
            .bg(rgb(0x22262e))
            .text_color(rgb(0xf0f2f5))
            .p_2()
            .child(
                div()
                    .id("orca-preview-layout")
                    .cursor_pointer()
                    .child(if self.sidebar {
                        "Use header layout"
                    } else {
                        "Use sidebar layout"
                    })
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_layout(cx))),
            );
        let terminal = div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .child(self.terminal.clone());
        let root = div().size_full().flex();
        if self.sidebar {
            root.flex_row().child(controls.w(px(170.))).child(terminal)
        } else {
            root.flex_col().child(controls).child(terminal)
        }
    }
}

pub fn run(args: &[String]) -> Result<()> {
    let [bridge, address, rest @ ..] = args else {
        bail!("usage: herdr-app orca-preview <bridge> <terminal> [screenshot.png]");
    };
    if rest.len() > 1 {
        bail!("expected at most one screenshot path");
    }
    let screenshot = rest.first().map(PathBuf::from);
    let test_signal = screenshot
        .as_ref()
        .and_then(|_| std::env::var_os("ORCA_PREVIEW_TEST_INTERACTION").map(PathBuf::from));
    let test_layout =
        screenshot.is_some() && std::env::var_os("ORCA_PREVIEW_TEST_LAYOUT").is_some();
    core_bin::use_core(PathBuf::from(bridge));
    let core = Core::connect()?;
    let address = address.clone();
    gpui_platform::application().run(move |cx| {
        let fonts = crate::settings::BUNDLED_FONTS
            .iter()
            .map(|font| std::borrow::Cow::Borrowed(*font))
            .collect();
        let _ = cx.text_system().add_fonts(fonts);
        mods::init(cx);
        let bounds = Bounds::centered(None, size(px(900.), px(520.)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            ..Default::default()
        };
        let mut connection = core.clone();
        let window = cx
            .open_window(options, |window, cx| {
                window.set_window_title("Herdr · Orca terminal");
                let terminal = cx.new(|cx| TerminalView::attach(core, address, (80, 24), cx));
                let focus = terminal.read(cx).focus_handle().clone();
                focus.focus(window, cx);
                cx.new(|_| PreviewLayout {
                    terminal,
                    sidebar: false,
                })
            })
            .expect("cannot open Orca preview");
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        cx.activate(true);
        cx.spawn(async move |cx| {
            loop {
                connection.closed().await;
                cx.background_executor().timer(Duration::from_secs(1)).await;
                loop {
                    if window.update(cx, |_, _, _| ()).is_err() {
                        return;
                    }
                    match cx
                        .background_executor()
                        .spawn(async { Core::connect() })
                        .await
                    {
                        Ok(core) => {
                            if window
                                .update(cx, |root, _, cx| {
                                    root.terminal.update(cx, |terminal, cx| {
                                        terminal.reattach(core.clone(), cx)
                                    });
                                })
                                .is_err()
                            {
                                return;
                            }
                            connection = core;
                            break;
                        }
                        Err(error) => {
                            eprintln!("herdr-app orca-preview reconnect: {error:#}");
                            cx.background_executor().timer(Duration::from_secs(1)).await;
                        }
                    }
                }
            }
        })
        .detach();
        if let Some(path) = screenshot {
            cx.spawn(async move |cx| {
                let handle: AnyWindowHandle = window.into();
                if test_layout {
                    cx.background_executor().timer(Duration::from_secs(2)).await;
                    let _ = window.update(cx, |root, _, cx| root.toggle_layout(cx));
                    eprintln!("Orca preview layout switched to sidebar");
                }
                let capture_delay = if let Some(signal) = test_signal {
                    for _ in 0..100 {
                        if signal.is_file() {
                            break;
                        }
                        cx.background_executor()
                            .timer(Duration::from_millis(100))
                            .await;
                    }
                    let _ =
                        handle.update(cx, |_, window, _| window.resize(size(px(670.), px(390.))));
                    cx.background_executor()
                        .timer(Duration::from_millis(500))
                        .await;
                    let _ = handle.update(cx, |_, window, cx| {
                        for key in ["x", "enter"] {
                            window.dispatch_keystroke(Keystroke::parse(key).unwrap(), cx);
                        }
                    });
                    6
                } else {
                    4
                };
                cx.background_executor()
                    .timer(Duration::from_secs(capture_delay))
                    .await;
                if let Err(error) = control::save_shot(window.into(), &mut cx.clone(), &path) {
                    eprintln!("herdr-app orca-preview: {error:#}");
                }
                cx.update(|cx| cx.quit());
            })
            .detach();
        }
    });
    Ok(())
}
