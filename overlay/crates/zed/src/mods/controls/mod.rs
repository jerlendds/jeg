//! Native controls live only for the mounted lifetime of one mod instance.
use super::*;
use editor::{Editor, EditorEvent, MultiBufferOffset};
use language::language_settings::SoftWrap;
use markdown::{Markdown, MarkdownElement, MarkdownFont, MarkdownOptions, MarkdownStyle};
use serde::Deserialize;
use std::{collections::BTreeMap, ops::Range};

#[derive(Clone, Copy, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Widget {
    Button,
    Checkbox,
    Toggle,
}

#[derive(Clone, Copy, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Input,
    Textarea,
    Markdown,
    Code,
    Editor,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Spec {
    pub id: usize,
    kind: Kind,
    source: String,
    callback: usize,
    intent: Option<Intent>,
    #[serde(default)]
    revision: usize,
    language: Option<String>,
    #[serde(default)]
    parse_html: bool,
    #[serde(default)]
    highlights: Vec<Range<usize>>,
    wrap: Option<bool>,
    auto_indent: Option<bool>,
    line_numbers: Option<bool>,
    folded: Option<bool>,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Intent {
    Focus,
    Blur,
}

// JS ranges use String.slice units. Native controls use UTF-8 bytes.
fn selection_units(text: &str, range: Range<usize>) -> Option<Range<usize>> {
    let start = text.get(..range.start)?.encode_utf16().count();
    Some(start..start + text.get(range)?.encode_utf16().count())
}

impl Spec {
    fn byte_highlights(&self) -> Result<Vec<Range<usize>>> {
        ensure!(self.highlights.len() <= 1024, "Too many highlights");
        let mut chars = self.source.chars();
        let (mut units, mut bytes) = (0, 0);
        let mut boundary = |target| -> Result<usize> {
            while units < target {
                let ch = chars
                    .next()
                    .ok_or_else(|| anyhow::anyhow!("Highlight outside source"))?;
                units += ch.len_utf16();
                bytes += ch.len_utf8();
            }
            ensure!(
                units == target,
                "Invalid UTF-16 highlight boundary or order"
            );
            Ok(bytes)
        };
        self.highlights
            .iter()
            .map(|range| {
                ensure!(range.start < range.end, "Empty highlight");
                Ok(boundary(range.start)?..boundary(range.end)?)
            })
            .collect()
    }

    fn configure(&self, editor: &mut Editor, cx: &mut Context<Editor>) {
        let code = matches!(self.kind, Kind::Code | Kind::Editor);
        let numbers = self.line_numbers.unwrap_or(code);
        editor.set_show_gutter(numbers, cx);
        editor.set_show_line_numbers(numbers, cx);
        editor.set_autoindent(self.auto_indent.unwrap_or(code));
        let wrap = self.kind != Kind::Input && self.wrap.unwrap_or(!code);
        editor.set_soft_wrap_mode(
            if wrap {
                SoftWrap::EditorWidth
            } else {
                SoftWrap::None
            },
            cx,
        );
    }

    pub fn validate(&self) -> Result<()> {
        ensure!(self.callback < 512 && self.id > 0, "Invalid control handle");
        self.byte_highlights()?;
        Ok(())
    }
}

enum Native {
    Text(Entity<Editor>),
    Document(Entity<Markdown>),
}

struct Mounted {
    native: Native,
    revision: usize,
    focus: FocusHandle,
    callback: usize,
    folded: Option<bool>,
    _subscription: Subscription,
    _syntax: Option<Task<()>>,
}

#[derive(Default)]
pub struct Controls(BTreeMap<usize, Mounted>);

impl Controls {
    pub fn element(&self, spec: &Spec, window: &Window, cx: &App) -> Option<AnyElement> {
        Some(match &self.0.get(&spec.id)?.native {
            Native::Text(editor) => editor.clone().into_any_element(),
            Native::Document(doc) => {
                let mut style = MarkdownStyle::themed(MarkdownFont::Editor, window, cx);
                style.links_as_text = true;
                gpui::div()
                    .id(("mod-markdown", spec.id))
                    .size_full()
                    .overflow_y_scroll()
                    .child(MarkdownElement::new(doc.clone(), style).literal_html(!spec.parse_html))
                    .into_any_element()
            }
        })
    }

    pub fn focused(&self, window: &Window, cx: &App) -> bool {
        self.0
            .values()
            .any(|item| item.focus.contains_focused(window, cx))
    }
}

impl ModView {
    pub(super) fn mount_controls(
        &mut self,
        tree: &Node,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        fn collect<'a>(node: &'a Node, specs: &mut BTreeMap<usize, &'a Spec>) -> Result<()> {
            if let Node::Element {
                control, children, ..
            } = node
            {
                if let Some(spec) = control {
                    ensure!(
                        specs.len() < 32 && specs.insert(spec.id, spec).is_none(),
                        "Duplicate or excess control"
                    );
                }
                for child in children {
                    collect(child, specs)?;
                }
            }
            Ok(())
        }
        let mut specs = BTreeMap::new();
        collect(tree, &mut specs)?;
        self.controls.0.retain(|id, item| {
            let keep = specs.contains_key(id);
            if !keep && item.focus.contains_focused(window, cx) {
                window.focus(&self.focus, cx);
            }
            keep
        });
        for (&id, spec) in &specs {
            let item = self
                .controls
                .0
                .entry(id)
                .or_insert_with(|| Mounted::new(spec, &self.project, window, cx));
            item.callback = spec.callback;
            match &item.native {
                Native::Document(doc) => {
                    ensure!(
                        doc.read(cx).source().as_str() == spec.source.as_str(),
                        "Markdown source changed"
                    );
                    let highlights = spec.byte_highlights()?;
                    if doc.read(cx).search_highlights() != highlights {
                        doc.update(cx, |doc, cx| {
                            doc.set_search_highlights(highlights, None, cx)
                        });
                    }
                }
                Native::Text(editor) => editor.update(cx, |editor, cx| {
                    spec.configure(editor, cx);
                    if item.folded != spec.folded {
                        match spec.folded {
                            Some(true) => editor.fold_all(&editor::actions::FoldAll, window, cx),
                            Some(false) => {
                                editor.unfold_all(&editor::actions::UnfoldAll, window, cx)
                            }
                            None => {}
                        }
                        item.folded = spec.folded;
                    }
                }),
            }
            // The first render may be a windowless probe. Apply each request once
            // when the live tree mounts, even if the probe saw it first.
            if item.revision == spec.revision {
                continue;
            }
            item.revision = spec.revision;
            match spec.intent {
                Some(Intent::Focus) => window.focus(&item.focus, cx),
                Some(Intent::Blur) if item.focus.contains_focused(window, cx) => {
                    window.focus(&self.focus, cx)
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn control_changed(
        &mut self,
        id: usize,
        value: &str,
        selection: Option<Range<usize>>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(item) = self.controls.0.get(&id) else {
            return;
        };
        let index = item.callback;
        if value.len() > 256 * 1024 {
            self.fail(anyhow::anyhow!("Control text too large"), cx);
            return;
        }
        if !self.authorized(cx) {
            return;
        }
        let selection = selection.and_then(|range| selection_units(value, range));
        let payload = json!({"value":value,"selection":selection});
        self.submit(super::Turn::Event(Some(index), payload), cx);
    }
}

impl Mounted {
    fn new(
        spec: &Spec,
        project: &WeakEntity<Project>,
        window: &mut Window,
        cx: &mut Context<ModView>,
    ) -> Self {
        let id = spec.id;
        let languages = project.upgrade().map(|p| p.read(cx).languages().clone());
        let mut syntax = None;
        let (native, focus, subscription) = if spec.kind == Kind::Markdown {
            let doc = cx.new(|cx| {
                Markdown::new_with_options(
                    spec.source.clone().into(),
                    languages,
                    None,
                    MarkdownOptions {
                        parse_html: spec.parse_html,
                        render_mermaid_diagrams: false,
                        ..Default::default()
                    },
                    cx,
                )
            });
            let mut last = None;
            let subscription = cx.observe_in(&doc, window, move |view, doc, window, cx| {
                let selection = doc.read(cx).selected_source_range();
                if last != selection {
                    last = selection.clone();
                    let source = doc.read(cx).source().clone();
                    view.control_changed(id, &source, selection, window, cx);
                }
            });
            let focus = doc.focus_handle(cx);
            (Native::Document(doc), focus, subscription)
        } else {
            let editor = cx.new(|cx| {
                let mut editor = if spec.kind == Kind::Input {
                    Editor::single_line(window, cx)
                } else {
                    Editor::multi_line(window, cx)
                };
                editor.set_text(spec.source.clone(), window, cx);
                editor.set_read_only(spec.kind == Kind::Code);
                editor.set_input_enabled(spec.kind != Kind::Code);
                editor.set_use_modal_editing(false);
                editor.hide_minimap_by_default(window, cx);
                editor.set_show_edit_predictions(Some(false), window, cx);
                editor
            });
            if let (Some(registry), Some(name), Some(buffer)) = (
                languages,
                spec.language.clone(),
                editor.read(cx).buffer().read(cx).as_singleton(),
            ) {
                let buffer = buffer.downgrade();
                syntax = Some(cx.spawn(async move |_, cx| {
                    if let Ok(language) = registry.language_for_name_or_extension(&name).await {
                        let _ =
                            buffer.update(cx, |buffer, cx| buffer.set_language(Some(language), cx));
                    }
                }));
            }
            let subscription = cx.subscribe_in(
                &editor,
                window,
                move |view, editor, event: &EditorEvent, window, cx| {
                    if matches!(
                        event,
                        EditorEvent::Edited { .. } | EditorEvent::SelectionsChanged { .. }
                    ) {
                        let (value, selection) = editor.update(cx, |editor, cx| {
                            let s = editor
                                .selections
                                .newest::<MultiBufferOffset>(&editor.display_snapshot(cx));
                            (editor.text(cx), s.start.0..s.end.0)
                        });
                        view.control_changed(id, &value, Some(selection), window, cx);
                    }
                },
            );
            let focus = editor.focus_handle(cx);
            (Native::Text(editor), focus, subscription)
        };
        Self {
            native,
            revision: 0,
            focus,
            callback: spec.callback,
            folded: None,
            _subscription: subscription,
            _syntax: syntax,
        }
    }
}

#[cfg(test)]
mod tests;
