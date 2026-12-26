use super::runtime::{Node, View};
use ::jni::{
    errors::{Error, ThrowRuntimeExAndDefault},
    objects::{JClass, JString},
    EnvUnowned,
};
use gpui::{
    div, prelude::*, px, AnyElement, Application, Context, ScrollDelta, ScrollEvent, ScrollSource,
    TouchPhase, Window, WindowOptions,
};
use gpui_mobile::android::jni;
use jeg_theme::provider::Snapshot;
use std::{fs, path::PathBuf, sync::LazyLock};

struct ActiveTheme(Snapshot);
impl gpui::Global for ActiveTheme {}
impl ActiveTheme {
    fn color(&self, role: &str) -> gpui::Rgba {
        gpui::Rgba::try_from(self.0.colors[role].as_str()).expect("validated palette")
    }
}

// Java receives FileObserver and configuration callbacks on Android threads.
// Only the GPUI event loop may touch its globals and the running QuickJS view.
static CHANGES: LazyLock<(
    async_channel::Sender<Snapshot>,
    async_channel::Receiver<Snapshot>,
)> = LazyLock::new(|| async_channel::bounded(1));

#[no_mangle]
pub extern "system" fn Java_dev_jeg_mobile_PreviewActivity_themeChanged<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    encoded: JString<'local>,
) {
    env.with_env(|env| -> Result<(), Error> {
        if let Ok(theme) = serde_json::from_str(&encoded.try_to_string(env)?) {
            let _ = CHANGES.0.force_send(theme);
        }
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

enum PreviewEvent {
    Reload,
    Script(String),
}

static EVENTS: LazyLock<(
    async_channel::Sender<PreviewEvent>,
    async_channel::Receiver<PreviewEvent>,
)> = LazyLock::new(|| async_channel::bounded(4));

#[no_mangle]
pub extern "system" fn Java_dev_jeg_mobile_PreviewActivity_scriptResult<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    encoded: JString<'local>,
) {
    env.with_env(|env| -> Result<(), Error> {
        let data = encoded.try_to_string(env)?;
        let _ = EVENTS.0.try_send(PreviewEvent::Script(data));
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

#[no_mangle]
pub extern "system" fn Java_dev_jeg_mobile_PreviewActivity_reloadView(
    _env: EnvUnowned<'_>,
    _class: JClass<'_>,
) {
    let _ = EVENTS.0.try_send(PreviewEvent::Reload);
}

enum Dialog {
    Commands,
    Themes,
}

fn show_dialog(dialog: Dialog) -> Result<(), String> {
    jni::with_env(|env| {
        let activity = jni::activity(env)?;
        env.call_method(
            &activity,
            match dialog {
                Dialog::Commands => ::jni::jni_str!("showCommandPalette"),
                Dialog::Themes => ::jni::jni_str!("showThemePicker"),
            },
            ::jni::jni_sig!("()V"),
            &[],
        )
        .map_err(|e| {
            env.exception_clear();
            e.to_string()
        })?;
        Ok(())
    })
}

#[no_mangle]
fn android_main(app: android_activity::AndroidApp) {
    jni::install_panic_hook();
    let path = app.internal_data_path().unwrap().join("view.js");
    let _platform = jni::init_platform(&app);
    Application::with_platform(jni::shared_platform().unwrap().into_rc()).run(move |cx| {
        let initial = CHANGES.1.try_recv().unwrap_or_else(|_| {
            let dark = jni::query_night_mode_via_jni();
            jeg_theme::provider::builtin(if dark {
                jeg_theme::Appearance::Dark
            } else {
                jeg_theme::Appearance::Light
            })
            .snapshot
        });
        cx.set_global(ActiveTheme(initial));
        cx.spawn(async move |cx| {
            while let Ok(next) = CHANGES.1.recv().await {
                cx.update(|cx| {
                    if cx.global::<ActiveTheme>().0 != next {
                        cx.set_global(ActiveTheme(next));
                    }
                });
            }
        })
        .detach();
        cx.open_window(WindowOptions::default(), move |_, cx| {
            cx.new(|cx| {
                let shortcut =
                    cx.listener(|this: &mut Preview, event: &gpui::KeystrokeEvent, _, cx| {
                        let key = &event.keystroke;
                        if key.modifiers.control && key.modifiers.shift && key.key == "p" {
                            cx.stop_propagation();
                            this.open_dialog(Dialog::Commands, cx);
                        }
                    });
                cx.intercept_keystrokes(shortcut).detach();
                cx.spawn(async move |this, cx| {
                    while let Ok(event) = EVENTS.1.recv().await {
                        if this
                            .update(cx, |this: &mut Preview, cx| {
                                match event {
                                    PreviewEvent::Reload => this.reload(cx),
                                    PreviewEvent::Script(data) => {
                                        if let Some(view) = &mut this.view {
                                            this.generation += 1;
                                            this.error = view.script_result(data).err();
                                        }
                                    }
                                }
                                cx.notify();
                            })
                            .is_err()
                        {
                            break;
                        }
                    }
                })
                .detach();
                cx.observe_global::<ActiveTheme>(|this: &mut Preview, cx| {
                    if let Some(view) = &mut this.view {
                        this.generation += 1;
                        this.error = view.set_theme(&cx.global::<ActiveTheme>().0).err();
                    }
                    cx.notify();
                })
                .detach();
                let mut preview = Preview {
                    path,
                    view: None,
                    error: None,
                    generation: 0,
                    pull: None,
                };
                preview.reload(cx);
                preview
            })
        })
        .detach();
    });
}

struct Preview {
    path: PathBuf,
    view: Option<View>,
    error: Option<String>,
    generation: u64,
    pull: Option<f32>,
}

impl Preview {
    fn open_dialog(&mut self, dialog: Dialog, cx: &mut Context<Self>) {
        if let Err(error) = show_dialog(dialog) {
            self.error = Some(error);
            cx.notify();
        }
    }

    // GPUI reports a finger pan at its original contact point. Count only
    // movement before lift, so a fling never opens the command palette.
    fn pull_commands(&mut self, event: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.source != ScrollSource::Touch {
            return;
        }
        let size = window.viewport_size();
        match event.touch_phase {
            TouchPhase::Started => {
                let centered = (event.position.x - size.width * 0.5).abs() <= size.width * 0.2;
                self.pull = (centered && event.position.y <= px(104.)).then_some(0.);
            }
            TouchPhase::Cancelled => self.pull = None,
            TouchPhase::Moved | TouchPhase::Ended => {}
        }
        if let (Some(pull), ScrollDelta::Pixels(delta)) = (&mut self.pull, event.delta) {
            *pull += f32::from(delta.y);
        }
        if event.touch_phase == TouchPhase::Ended {
            let threshold = (f32::from(size.height) * 0.2).clamp(112., 184.);
            if self
                .pull
                .take()
                .is_some_and(|distance| distance >= threshold)
            {
                self.open_dialog(Dialog::Commands, cx);
            }
        }
    }

    fn reload(&mut self, cx: &gpui::App) {
        let load = || {
            let root = self.path.parent().unwrap();
            let selected = root.join("selected-screen.json");
            if selected.exists() {
                let screen: crate::screens::Screen =
                    serde_json::from_slice(&fs::read(selected).map_err(|e| e.to_string())?)
                        .map_err(|e| e.to_string())?;
                return View::with_screen(
                    &screen.source,
                    &cx.global::<ActiveTheme>().0,
                    Some((&screen, root)),
                );
            }
            if !self.path.exists() {
                fs::write(&self.path, include_str!("../view.js")).map_err(|e| e.to_string())?;
            }
            View::with_theme(
                &fs::read_to_string(&self.path).map_err(|e| e.to_string())?,
                &cx.global::<ActiveTheme>().0,
            )
        };
        match load() {
            Ok(view) => {
                self.view = Some(view);
                self.error = None;
                self.generation += 1;
            }
            Err(e) => self.error = Some(format!("Could not run this screen.\n{e}")),
        }
    }

    fn element(&self, node: &Node, scale: f32, cx: &mut Context<Self>) -> AnyElement {
        if let Some(text) = &node.text {
            return text.clone().into_any_element();
        }
        let style = &node.style;
        let length = |value: f32| px(value.clamp(-10000., 10000.) * scale);
        let mut el = div()
            .flex()
            .gap(length(node.spacing.clamp(0., 1024.)))
            .p(length(node.padding.clamp(0., 1024.)))
            .rounded(length(style.rounded.clamp(0., 1024.)));
        if node.column {
            el = el.flex_col()
        }
        if let Some(bg) = style.bg {
            el = el.bg(bg)
        }
        if let Some(color) = style.text_color {
            el = el.text_color(color)
        }
        if let Some(size) = style.text_size {
            el = el.text_size(length(size.clamp(1., 256.)))
        }
        el = match style.align.as_deref() {
            Some("center") => el.items_center(),
            Some("start") => el.items_start(),
            Some("end") => el.items_end(),
            _ => el,
        };
        el = match style.justify.as_deref() {
            Some("center") => el.justify_center(),
            Some("end") => el.justify_end(),
            Some("between") => el.justify_between(),
            _ => el,
        };
        if style.absolute {
            el = el.absolute();
        }
        if style.nowrap {
            el = el.whitespace_nowrap();
        }
        if style.clip {
            el = el.overflow_hidden();
        }
        if let Some(x) = style.left {
            el = el.left(length(x));
        }
        if let Some(y) = style.top {
            el = el.top(length(y));
        }
        if let Some(w) = style.w {
            el = el.w(length(w.max(0.)));
        }
        if let Some(h) = style.h {
            el = el.h(length(h.max(0.)));
        }
        if let Some(drawing) = &node.drawing {
            let [w, h] = drawing.view;
            if style.w.is_none() {
                el = el.w(length(w));
            }
            if style.h.is_none() {
                el = el.h(length(h));
            }
            let drawing = drawing.clone();
            el = el.flex_none().overflow_hidden().child(
                gpui::canvas(
                    |_, _, _| (),
                    move |bounds, _, window, _| drawing.paint(bounds, window),
                )
                .absolute()
                .size_full(),
            );
        }
        for child in &node.items {
            el = el.child(self.element(child, scale, cx))
        }
        if let Some(id) = node.action {
            let generation = self.generation;
            return el
                .id(id)
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    if this.generation != generation {
                        return;
                    }
                    if let Some(view) = &mut this.view {
                        this.generation += 1;
                        if let Err(e) = view.update(Some(id)) {
                            this.error = Some(e);
                            this.view = None;
                        }
                        window.refresh();
                        cx.notify();
                    }
                }))
                .into_any_element();
        }
        el.into_any_element()
    }
}

impl Render for Preview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.global::<ActiveTheme>();
        let raised = theme.color("raised");
        let background = theme.color("background");
        let foreground = theme.color("foreground");
        let error_color = theme.color("ansi1");
        let button = || div().p(px(12.)).rounded(px(10.)).bg(raised);
        let mut content = div().id("content").flex_1().overflow_y_scroll().pb(px(48.));
        if let Some(error) = &self.error {
            content = content.child(
                div()
                    .p(px(16.))
                    .text_color(error_color)
                    .child(error.chars().take(1024).collect::<String>()),
            );
        }
        if let Some(view) = &self.view {
            // A root canvas and its hit targets share one coordinate system.
            let scale = match &view.tree.drawing {
                Some(d) if view.tree.style.w.is_none() && view.tree.style.h.is_none() => {
                    (f32::from(window.viewport_size().width) / d.view[0]).min(4.)
                }
                _ => 1.,
            };
            content = content.child(self.element(&view.tree, scale, cx))
        }
        div()
            .size_full()
            .flex()
            .flex_col()
            .on_scroll(cx.listener(Self::pull_commands))
            .pt(px(48.))
            .bg(background)
            .text_color(foreground)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .p(px(12.))
                    .child(div().flex_1().child("Preview"))
                    .child(button().id("theme").child("Theme").on_click(
                        cx.listener(|this, _, _, cx| this.open_dialog(Dialog::Themes, cx)),
                    ))
                    .child(button().id("back").child("Back").on_click(cx.listener(
                        |this, _, _, cx| {
                            if let Err(e) = jni::close_preview() {
                                this.error = Some(e);
                                cx.notify();
                            }
                        },
                    )))
                    .child(button().id("run").child("Run").on_click(cx.listener(
                        |this, _, _, cx| {
                            this.reload(cx);
                            cx.notify();
                        },
                    ))),
            )
            .child(content)
    }
}

pub(crate) fn propose_message(thread: &str, text: &str) -> Result<(), String> {
    jni::with_env(|env| {
        let activity = jni::activity(env)?;
        let id = env.new_string(thread).map_err(|e| e.to_string())?;
        let body = env.new_string(text).map_err(|e| e.to_string())?;
        env.call_method(
            &activity,
            ::jni::jni_str!("proposeMessage"),
            ::jni::jni_sig!("(Ljava/lang/String;Ljava/lang/String;)V"),
            &[::jni::objects::JValue::Object(&id), ::jni::objects::JValue::Object(&body)],
        ).map_err(|e| { env.exception_clear(); e.to_string() })?;
        Ok(())
    })
}

pub(crate) fn run_script(name: &str, options: &str) -> Result<(), String> {
    jni::with_env(|env| {
        let activity = jni::activity(env)?;
        let id = env.new_string(name).map_err(|e| e.to_string())?;
        let body = env.new_string(options).map_err(|e| e.to_string())?;
        env.call_method(
            &activity,
            ::jni::jni_str!("runScript"),
            ::jni::jni_sig!("(Ljava/lang/String;Ljava/lang/String;)V"),
            &[::jni::objects::JValue::Object(&id), ::jni::objects::JValue::Object(&body)],
        ).map_err(|e| { env.exception_clear(); e.to_string() })?;
        Ok(())
    })
}
