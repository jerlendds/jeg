mod feedback;
mod status;
use super::{Caller, CommandError, Definition, Mods, Permission, Request, catalog, commands};
use gpui::{
    App, AppContext as _, BorrowAppContext as _, Context, Entity, EntityId, Global,
    SystemNotification, Window,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::Arc,
    time::Duration,
};
use workspace::{Toast, Workspace, notifications::NotificationId};

pub(super) fn privacy() -> Value {
    json!({"usageMetrics":false,"diagnosticUploads":false})
}

pub(super) fn compose(
    owner: &Entity<Workspace>,
    message: String,
    window: &mut Window,
    cx: &mut App,
) -> Result<(), CommandError> {
    owner.update(cx, |workspace, cx| {
        if workspace.has_active_modal(window, cx) {
            return Err(CommandError::target());
        }
        workspace.toggle_modal(window, cx, move |window, cx| {
            feedback::Composer::new(message, window, cx)
        });
        Ok(())
    })
}

pub(super) fn schema() -> Value {
    json!({
        "message":{"type":"string","maxLength":512},
        "title":{"type":"string","maxLength":120},
        "body":{"type":"string","maxLength":512},
        "level":{"enum":["info","warning","error"]},
        "icon":{"enum":["check","bell","warning"]},
        "timeoutMs":{"type":"integer","minimum":1000,"maximum":30000},
        "event":{"enum":["done","blocked"]},
        "eventId":{"type":"string","maxLength":96},
        "acknowledged":{"type":"boolean"},
        "action":{"enum":["diagnostics.open"]}
    })
}

#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum Level {
    Info,
    Warning,
    Error,
}
#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum Icon {
    Check,
    Bell,
    Warning,
}
#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "lowercase")]
enum Event {
    Done,
    Blocked,
}
#[derive(Deserialize, Clone, Copy)]
enum Action {
    #[serde(rename = "diagnostics.open")]
    Diagnostics,
}

impl Action {
    fn request(self) -> Request {
        let command = match self {
            Self::Diagnostics => "diagnostics.open",
        };
        Request {
            command: command.into(),
            args: Value::Null,
            window_id: None,
            ticket: None,
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Alert {
    title: Option<String>,
    #[serde(alias = "message")]
    body: Option<String>,
    level: Option<Level>,
    icon: Option<Icon>,
    timeout_ms: Option<u64>,
    event: Option<Event>,
    event_id: Option<String>,
    #[serde(default)]
    acknowledged: bool,
    action: Option<Action>,
}
impl Alert {
    pub(super) fn parse(args: Value, caller: Caller<'_>) -> Result<Self, CommandError> {
        let alert = Self::decode(args)?;
        if alert.action.is_some()
            && !matches!(caller, Caller::Mod(d) if d.allows(Permission::OpenDiagnostics))
        {
            return Err(CommandError::denied());
        }
        Ok(alert)
    }
    fn decode(args: Value) -> Result<Self, CommandError> {
        let a: Self = serde_json::from_value(args).map_err(|_| CommandError::arguments())?;
        let valid = |s: &Option<String>, max| {
            s.as_ref()
                .is_none_or(|s| !s.trim().is_empty() && s.len() <= max && !s.contains('\0'))
        };
        if !valid(&a.title, 120)
            || !valid(&a.body, 512)
            || !valid(&a.event_id, 96)
            || (a.title.is_none() && a.body.is_none() && !a.acknowledged)
            || (a.event.is_some() || a.acknowledged) && a.event_id.is_none()
            || !(1000..=30000).contains(&a.timeout_ms.unwrap_or(5000))
        {
            return Err(CommandError::arguments());
        }
        Ok(a)
    }
    fn background_event(&self, focused: bool) -> Option<Event> {
        if focused || self.acknowledged {
            None
        } else {
            self.event
        }
    }
    fn render(&self, name: &str, compact: bool) -> String {
        let level = match self.level {
            Some(Level::Warning) => " Warning",
            Some(Level::Error) => " Error",
            _ => "",
        };
        let icon = match self.icon {
            Some(Icon::Check) => "✓ ",
            Some(Icon::Bell) => "🔔 ",
            Some(Icon::Warning) => "⚠ ",
            None => "",
        };
        let text = [self.title.as_deref(), self.body.as_deref()]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(if compact { " — " } else { "\n" });
        format!("{name}{level}: {icon}{text}")
    }
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
struct Preferences {
    done: bool,
    blocked: bool,
    system: bool,
    badge: bool,
    attention: bool,
    compact_layouts: HashSet<String>,
}
impl Preferences {
    fn load() -> Self {
        catalog::read_file(&paths::config_dir().join("alerts.json"), 16384)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }
    fn sound(&self, event: Event) -> Option<audio::Sound> {
        match event {
            Event::Done if self.done => Some(audio::Sound::AgentDone),
            Event::Blocked if self.blocked => Some(audio::Sound::Mute),
            _ => None,
        }
    }
}

#[derive(Default)]
struct History {
    recent: VecDeque<String>,
    current: Option<String>,
    // Dropping the task cancels the old timeout before a replacement appears.
    timeout: Option<gpui::Task<()>>,
    system: bool,
    badge: bool,
}
enum Decision {
    Skip,
    Clear,
    Display,
}
impl History {
    fn accept(&mut self, alert: &Alert) -> Decision {
        if let Some(id) = &alert.event_id {
            let seen = self.recent.contains(id);
            if !seen {
                if self.recent.len() == 128 {
                    self.recent.pop_front();
                }
                self.recent.push_back(id.clone());
            }
            if alert.acknowledged {
                if self.current.as_ref() != Some(id) {
                    return Decision::Skip;
                }
                self.current = None;
                return Decision::Clear;
            }
            if seen {
                return Decision::Skip;
            }
        }
        self.current = alert.event_id.clone();

        Decision::Display
    }
}

#[derive(Default)]
struct Alerts(HashMap<(EntityId, String), History>);
impl Global for Alerts {}

fn tag(owner: EntityId, id: &str) -> String {
    format!("jeg-mod-{owner}-{id}")
}

fn refresh_badge(cx: &App) {
    #[cfg(target_os = "macos")]
    dock::set(cx.global::<Alerts>().0.values().any(|state| state.badge));
    #[cfg(not(target_os = "macos"))]
    let _ = cx;
}
#[cfg(target_os = "macos")]
mod dock;

pub(super) fn register(workspace: &Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    let owner = cx.entity_id();
    let source = cx.global::<super::agents::AttentionEvents>().0.clone();
    cx.subscribe_in(
        &source,
        window,
        move |workspace, _, (identity, transition, program), window, cx| {
            use terminal::jeg_agents::Status;
            if !super::agents::contains(workspace, window, cx, identity) {
                return;
            }
            let tag = format!("jeg-agent-{owner}-{identity:?}");
            let event = match transition.current {
                Status::Done => Event::Done,
                Status::Blocked => Event::Blocked,
                _ => {
                    cx.dismiss_system_notification(&tag).detach();
                    return;
                }
            };
            if window.is_window_active() {
                return;
            }
            let prefs = Preferences::load();
            if let Some(sound) = prefs.sound(event) {
                audio::Audio::play_sound(sound, cx);
            }
            if prefs.attention {
                window.request_attention();
            }
            if prefs.system {
                cx.show_system_notification(SystemNotification {
                    tag: tag.into(),
                    title: program["name"]
                        .as_str()
                        .unwrap_or("Agent")
                        .to_owned()
                        .into(),
                    body: transition.current.name().into(),
                    actions: vec![],
                });
            }
        },
    )
    .detach();
    let status = cx.new(|cx| {
        cx.observe_global::<Alerts>(|_, cx| cx.notify()).detach();
        status::Badge(owner)
    });
    workspace
        .status_bar()
        .update(cx, |bar, cx| bar.add_right_item(status, window, cx));
    cx.observe_window_activation(window, move |_, window, cx| {
        if window.is_window_active() {
            clear_window(owner, false, cx)
        }
    })
    .detach();
    cx.on_release(move |_, cx| clear_window(owner, true, cx))
        .detach();
}

fn clear_window(owner: EntityId, remove: bool, cx: &mut App) {
    if !cx.has_global::<Alerts>() {
        return;
    }
    cx.update_default_global::<Alerts, _>(|alerts, cx| {
        alerts.0.retain(|(key, id), state| {
            if *key != owner {
                return true;
            }
            state.badge = false;
            if std::mem::take(&mut state.system) {
                cx.dismiss_system_notification(&tag(owner, id)).detach();
            }
            !remove
        });
    });
    refresh_badge(cx);
}

pub(super) fn show(
    alert: Alert,
    definition: &Arc<Definition>,
    owner: &Entity<Workspace>,
    window: &mut Window,
    cx: &mut App,
) {
    let key = (owner.entity_id(), definition.id.clone());
    let id = NotificationId::composite::<Alerts>(definition.id.clone());
    let prefs = Preferences::load();
    let event = alert.background_event(window.is_window_active());
    let tag = tag(key.0, &key.1);
    let decision = cx.update_default_global::<Alerts, _>(|alerts, cx| {
        let state = alerts.0.entry(key.clone()).or_default();
        let decision = state.accept(&alert);
        if !matches!(decision, Decision::Skip) {
            state.timeout = None;
            let background = matches!(decision, Decision::Display) && event.is_some();
            state.badge = background && prefs.badge;
            let system = background && prefs.system;
            if state.system && !system {
                cx.dismiss_system_notification(&tag).detach();
            }
            state.system = system;
        }
        decision
    });
    if matches!(decision, Decision::Skip) {
        return;
    }
    refresh_badge(cx);
    if matches!(decision, Decision::Clear) {
        owner.update(cx, |ws, cx| ws.dismiss_toast(&id, cx));
        return;
    }
    let compact = workspace::jeg_layout::active_file(cx).is_some_and(|path| {
        path.file_stem()
            .and_then(|s| s.to_str())
            .is_some_and(|name| prefs.compact_layouts.contains(name))
    });
    let message = alert.render(&definition.manifest.name, compact);
    if let Some(event) = event {
        if let Some(sound) = prefs.sound(event) {
            audio::Audio::play_sound(sound, cx)
        }
        if prefs.attention {
            window.request_attention()
        }
        if prefs.system {
            cx.show_system_notification(SystemNotification {
                tag: tag.into(),
                title: "Jeg".into(),
                body: message.clone().into(),
                actions: vec![],
            });
        }
    }
    let mut toast = Toast::new(id.clone(), message);
    if let Some(action) = alert.action {
        let weak = owner.downgrade();
        let definition = definition.clone();
        toast = toast.on_click("Open diagnostics", move |window, cx| {
            let Some(owner) = weak.upgrade() else { return };
            if !cx
                .global::<Mods>()
                .0
                .read(cx)
                .mods
                .get(&definition.id)
                .is_some_and(|d| Arc::ptr_eq(d, &definition))
            {
                return;
            }
            let request = action.request();
            let _ = commands::execute(Caller::Mod(&definition), request, &owner, window, cx, None);
        });
    }
    let timeout = owner.update(cx, |ws, cx| {
        ws.show_toast(toast, cx);
        cx.spawn(async move |ws, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(alert.timeout_ms.unwrap_or(5000)))
                .await;
            let _ = ws.update(cx, |ws, cx| ws.dismiss_toast(&id, cx));
        })
    });
    cx.update_global::<Alerts, _>(|alerts, _| {
        if let Some(state) = alerts.0.get_mut(&key) {
            state.timeout = Some(timeout);
        }
    });
}

#[cfg(test)]
mod tests;
