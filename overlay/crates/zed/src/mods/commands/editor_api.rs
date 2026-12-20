use super::super::{ModView, Mods, Permission, Turn};
use super::{CommandError, id};
use editor::{
    Editor,
    mod_extensions::{Decoration, Decorations},
};
use gpui::{App, Entity, EntityId, WeakEntity, Window, rgba};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;
use ui::prelude::*;
use workspace::Workspace;

#[derive(Default)]
pub(in crate::zed::mods) struct Session {
    editor: Option<WeakEntity<Editor>>,
    viewport: Option<gpui::Subscription>,
    subscription: Option<gpui::Subscription>,
    clicks: Option<gpui::Subscription>,
    decorations: Decorations,
}

impl Session {
    pub(in crate::zed::mods) fn clear(&mut self, cx: &mut App) {
        self.viewport = None;
        self.subscription = None;
        self.clicks = None;
        if let Some(editor) = self.editor.take().and_then(|weak| weak.upgrade()) {
            editor.update(cx, |editor, cx| {
                editor.clear_mod_decorations(&mut self.decorations, cx)
            });
        }
        self.decorations = Decorations::default();
    }
}

impl ModView {
    pub(in crate::zed::mods) fn editor_event(
        &mut self,
        reason: &str,
        editor: Option<EntityId>,
        cx: &mut gpui::Context<Self>,
    ) {
        if self.definition.allows(Permission::ReadEditor) && self.script.is_some() {
            self.submit(
                Turn::Enqueue(
                    json!({"command":"editor.changed","args":{
                        "reason":reason, "editor":editor.map(id)
                    }})
                    .to_string(),
                ),
                cx,
            );
        }
    }

    pub(in crate::zed::mods) fn active_editor_changed(
        &mut self,
        workspace: &Entity<Workspace>,
        cx: &mut gpui::Context<Self>,
    ) {
        if !self.definition.allows(Permission::ReadEditor) {
            return;
        }
        let editor = workspace.read(cx).active_item_as::<Editor>(cx);
        if self.decorations.editor != editor.as_ref().map(Entity::downgrade) {
            self.decorations.clear(cx);
        }
        self.editor_event("active", editor.map(|e| e.entity_id()), cx);
    }

    fn watch_editor(&mut self, editor: &Entity<Editor>, cx: &mut gpui::Context<Self>) {
        if self.decorations.editor.as_ref() == Some(&editor.downgrade()) {
            return;
        }
        self.decorations.clear(cx);
        self.decorations.editor = Some(editor.downgrade());
        self.decorations.subscription = Some(cx.subscribe(
            editor,
            |view, editor, event: &editor::EditorEvent, cx| {
                use editor::EditorEvent;
                let reason = match event {
                    EditorEvent::BufferEdited => "document",
                    EditorEvent::ScrollPositionChanged { .. } => "scroll",
                    EditorEvent::CapabilityChanged => "capability",
                    EditorEvent::Focused => "focus",
                    EditorEvent::FileHandleChanged => "file",
                    _ => return,
                };
                view.editor_event(reason, Some(editor.entity_id()), cx);
            },
        ));
        let mut rows = editor.read(cx).visible_line_count();
        self.decorations.viewport = Some(cx.observe(editor, move |view, editor, cx| {
            let current = editor.read(cx).visible_line_count();
            if rows != current {
                rows = current;
                view.editor_event("viewport", Some(editor.entity_id()), cx);
            }
        }));
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Swatch {
    offset: usize,
    end: Option<usize>,
    color: String,
}

fn parse_color(color: &str) -> Result<u32, CommandError> {
    let digits = color
        .strip_prefix('#')
        .ok_or_else(CommandError::arguments)?;
    if !matches!(digits.len(), 6 | 8) || !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(CommandError::arguments());
    }
    let value = u32::from_str_radix(digits, 16).map_err(|_| CommandError::arguments())?;
    Ok(if digits.len() == 6 {
        value << 8 | 255
    } else {
        value
    })
}

pub(super) fn execute(
    action: &str,
    args: Value,
    origin: EntityId,
    owner: &Entity<Workspace>,
    window: &mut Window,
    cx: &mut App,
) -> Result<Value, CommandError> {
    let view = cx
        .global::<Mods>()
        .0
        .read(cx)
        .views
        .iter()
        .filter_map(|weak| weak.upgrade())
        .find(|view| view.entity_id() == origin)
        .ok_or_else(CommandError::stale)?;
    if view.read(cx).workspace != owner.downgrade()
        || view.read(cx).window != window.window_handle()
    {
        return Err(CommandError::target());
    }
    let editor = owner
        .read(cx)
        .active_item_as::<Editor>(cx)
        .ok_or_else(CommandError::target)?;
    let key = id(editor.entity_id());
    if action == "editor.visible" {
        view.update(cx, |view, cx| view.watch_editor(&editor, cx));
        let (version, start, text) = editor
            .update(cx, |editor, cx| editor.mod_visible_text(cx))
            .ok_or_else(CommandError::target)?;
        return Ok(
            json!({"editor": key, "version":version,"start":start,"end":start + text.len(),"text":text,"readOnly":editor.read(cx).read_only(cx)}),
        );
    }
    if args["editor"].as_str() != Some(key.as_str()) {
        return Err(CommandError::stale());
    }
    let number = |name: &str| {
        args[name]
            .as_u64()
            .and_then(|v| usize::try_from(v).ok())
            .ok_or_else(CommandError::arguments)
    };
    let version = number("version")?;
    if action == "editor.replace" {
        let text = args["text"]
            .as_str()
            .filter(|s| s.len() <= 65536)
            .ok_or_else(CommandError::arguments)?;
        let range = number("start")?..number("end")?;
        editor
            .update(cx, |editor, cx| {
                editor.apply_mod_edits(version, vec![(range, text.to_owned())], window, cx)
            })
            .map_err(|e| CommandError::new("editor_edit", e))?;
        return Ok(json!({"accepted":true}));
    }
    let swatches: Vec<Swatch> =
        serde_json::from_value(args["swatches"].clone()).map_err(|_| CommandError::arguments())?;
    if swatches.len() > 512 {
        return Err(CommandError::arguments());
    }
    let generation = view.read(cx).runtime_generation;
    let mut decorations = Vec::new();
    let mut ranges = Vec::new();
    for (index, swatch) in swatches.into_iter().enumerate() {
        let color = parse_color(&swatch.color)?;
        let offset = swatch.offset;
        if let Some(end) = swatch.end {
            if end <= offset || end - offset > 1024 {
                return Err(CommandError::arguments());
            }
            ranges.push((index, offset..end));
        }
        let target = view.downgrade();
        let key = key.clone();
        decorations.push(Decoration {
            offset,
            end: swatch.end,
            render: Arc::new(move |_| {
                let target = target.clone();
                let key = key.clone();
                div()
                    .id(gpui::SharedString::from(format!("jeg-color-{origin}-{index}")))
                    .size_3()
                    .border_1()
                    .border_color(rgba(0x888888ff))
                    .bg(rgba(color))
                    .cursor_pointer()
                    .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(move |_, window, cx| {
                        cx.stop_propagation();
                        let point = window.mouse_position();
                        if let Some(view) = target.upgrade() {
                            view.update(cx, |view, cx| {
                                if view.runtime_generation == generation && view.authorized(cx) {
                                    let payload = json!({"command":"editor.swatch","args":{
                                        "editor":key,"version":version,"index":index,"offset":offset,
                                        "x":f32::from(point.x),"y":f32::from(point.y)
                                    }});
                                    view.submit(Turn::Enqueue(payload.to_string()), cx);
                                }
                            });
                        }
                    }).into_any_element()
            }),
        });
    }
    view.update(cx, |view, cx| {
        view.watch_editor(&editor, cx);
        let session = &mut view.decorations;
        editor
            .update(cx, |editor, cx| {
                editor.replace_mod_decorations(&mut session.decorations, version, decorations, cx)
            })
            .map_err(|e| CommandError::new("editor_decorations", e))?;
        session.clicks = if ranges.is_empty() {
            None
        } else {
            Some(cx.subscribe(
                &editor,
                move |view, _, click: &editor::mod_extensions::TextClick, cx| {
                    if click.version != version || view.runtime_generation != generation {
                        return;
                    }
                    if let Some((index, range)) = ranges
                        .iter()
                        .find(|(_, range)| range.contains(&click.offset))
                        && view.authorized(cx)
                    {
                        let payload = json!({"command":"editor.swatch","args":{
                            "editor":key,"version":version,"index":index,"offset":range.start,
                            "x":f32::from(click.position.x),"y":f32::from(click.position.y)
                        }});
                        view.submit(Turn::Enqueue(payload.to_string()), cx);
                    }
                },
            ))
        };

        Ok(json!({"accepted":true}))
    })
}

#[cfg(test)]
mod tests {
    use super::super::{Caller, Request, check};
    use super::*;
    use crate::zed::mods::{
        catalog::{Definition, Permission, parse_manifest},
        runtime::Sources,
    };

    #[test]
    fn editor_permissions() {
        use Permission::*;
        for grants in [
            vec![],
            vec![ReadEditor],
            vec![WriteEditor, DecorateEditor],
            vec![ReadEditor, DecorateEditor],
            vec![ReadEditor, WriteEditor],
        ] {
            let mut manifest = parse_manifest("sample", "{}").unwrap();
            manifest.permissions = grants.clone();
            let definition = Arc::new(Definition {
                id: "sample".into(),
                manifest,
                source: Some(Arc::new(Sources::single(""))),
            });
            for (command, permission, args) in [
                ("editor.visible", ReadEditor, json!({})),
                (
                    "editor.decorate",
                    DecorateEditor,
                    json!({"editor":"1","version":1,"swatches":[]}),
                ),
                (
                    "editor.replace",
                    WriteEditor,
                    json!({"editor":"1","version":1,"start":0,"end":1,"text":""}),
                ),
            ] {
                let request = Request {
                    command: command.into(),
                    args,
                    window_id: None,
                    ticket: None,
                };
                assert!(check(Caller::User, &request).is_err());
                assert_eq!(
                    check(Caller::Mod(&definition), &request).is_ok(),
                    grants.contains(&ReadEditor) && grants.contains(&permission)
                );
            }
        }
    }
}
