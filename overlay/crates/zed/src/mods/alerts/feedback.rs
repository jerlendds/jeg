use editor::Editor;
use gpui::{
    App, AppContext as _, ClipboardEntry, ClipboardItem, Context, DismissEvent, Entity,
    EventEmitter, ExternalPaths, FocusHandle, Focusable, Image, ImageFormat, PathPromptOptions,
    RenderImage, Window, img, px,
};
use std::{io::Read, path::PathBuf, sync::Arc};
use ui::{Button, Label, h_flex, prelude::*, v_flex};
use workspace::ModalView;

const MAX_IMAGES: usize = 3;
const MAX_BYTES: usize = 5 * 1024 * 1024;
const LIMITS: &str = "Up to 3 PNGs, each ≤5 MiB and ≤12 megapixels.";

enum Source {
    File(PathBuf),
    Paste(Vec<u8>),
}
impl Source {
    fn read(self) -> Option<Vec<u8>> {
        match self {
            Self::Paste(bytes) => Some(bytes),
            Self::File(path) => {
                let meta = std::fs::symlink_metadata(&path).ok()?;
                if !meta.is_file() || meta.len() > MAX_BYTES as u64 {
                    return None;
                }
                let mut bytes = Vec::new();
                std::fs::File::open(path)
                    .ok()?
                    .take(MAX_BYTES as u64 + 1)
                    .read_to_end(&mut bytes)
                    .ok()?;
                Some(bytes)
            }
        }
    }
}

fn bounded_png(bytes: &[u8]) -> bool {
    if bytes.len() > MAX_BYTES
        || !bytes.starts_with(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR")
        || bytes.len() < 24
    {
        return false;
    }
    let w = u32::from_be_bytes(bytes[16..20].try_into().unwrap());
    let h = u32::from_be_bytes(bytes[20..24].try_into().unwrap());
    (1..=8192).contains(&w) && (1..=8192).contains(&h) && w * h <= 12_000_000
}

pub(super) struct Composer {
    draft: Entity<Editor>,
    images: Vec<(Image, Arc<RenderImage>)>,
    status: &'static str,
    loading: bool,
}
impl Composer {
    pub(super) fn new(message: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            draft: cx.new(|cx| {
                let mut editor = Editor::multi_line(window, cx);
                editor.set_text(message, window, cx);
                editor
            }),
            images: vec![],
            status: LIMITS,
            loading: false,
        }
    }
    fn attach(&mut self, sources: Vec<Source>, cx: &mut Context<Self>) {
        if self.loading || sources.is_empty() || sources.len() + self.images.len() > MAX_IMAGES {
            self.status = "Cannot add screenshots. Wait for previews and check the limits.";
            cx.notify();
            return;
        }
        self.loading = true;
        self.status = "Loading previews…";
        cx.notify();
        let renderer = cx.svg_renderer();
        cx.spawn(async move |this, cx| {
            let previews = cx
                .background_executor()
                .spawn(async move {
                    sources
                        .into_iter()
                        .map(|source| {
                            let bytes = source.read()?;
                            if !bounded_png(&bytes) {
                                return None;
                            }
                            let image = Image::from_bytes(ImageFormat::Png, bytes);
                            let preview = image.to_image_data(renderer.clone()).ok()?;
                            Some((image, preview))
                        })
                        .collect::<Option<Vec<_>>>()
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.loading = false;
                if let Some(images) = previews {
                    this.images.extend(images);
                    this.status = LIMITS;
                } else {
                    this.status = "Could not load selection. Check PNG format and limits."
                }
                cx.notify();
            });
        })
        .detach();
    }
    fn files(&mut self, paths: &[PathBuf], cx: &mut Context<Self>) {
        self.attach(
            paths
                .iter()
                .take(MAX_IMAGES + 1)
                .cloned()
                .map(Source::File)
                .collect(),
            cx,
        );
    }
}
impl EventEmitter<DismissEvent> for Composer {}
impl ModalView for Composer {}
impl Focusable for Composer {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.draft.focus_handle(cx)
    }
}
impl Render for Composer {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .elevation_3(cx)
            .occlude()
            .p_3()
            .gap_2()
            .w(px(520.))
            .on_drop(
                cx.listener(|this, paths: &ExternalPaths, _, cx| this.files(paths.paths(), cx)),
            )
            .child(Label::new("Review feedback"))
            .child(Label::new(
                "Local draft only. Nothing is sent. Check screenshots for private data.",
            ))
            .child(div().h(px(128.)).child(self.draft.clone()))
            .child(
                h_flex()
                    .gap_2()
                    .child(Button::new("pick", "Choose PNGs").on_click(cx.listener(
                        |_, _, _, cx| {
                            let dialog = cx.prompt_for_paths(PathPromptOptions {
                                files: true,
                                directories: false,
                                multiple: true,
                                prompt: None,
                            });
                            cx.spawn(async move |this, cx| {
                                if let Ok(Ok(Some(paths))) = dialog.await {
                                    let _ = this.update(cx, |this, cx| this.files(&paths, cx));
                                }
                            })
                            .detach();
                        },
                    )))
                    .child(
                        Button::new("paste", "Paste screenshot").on_click(cx.listener(
                            |this, _, _, cx| {
                                let item = cx.read_from_clipboard();
                                let sources = item
                                    .iter()
                                    .flat_map(|item| item.entries())
                                    .filter_map(|entry| match entry {
                                        ClipboardEntry::Image(image)
                                            if image.bytes.len() <= MAX_BYTES =>
                                        {
                                            Some(Source::Paste(image.bytes.clone()))
                                        }
                                        _ => None,
                                    })
                                    .take(MAX_IMAGES + 1)
                                    .collect();
                                this.attach(sources, cx)
                            },
                        )),
                    )
                    .child(Label::new("or drop PNGs here")),
            )
            .child(Label::new(self.status))
            .child(
                h_flex()
                    .gap_2()
                    .children(self.images.iter().enumerate().map(|(i, (_, preview))| {
                        v_flex()
                            .child(
                                img(preview.clone())
                                    .object_fit(gpui::ObjectFit::Contain)
                                    .w(px(148.))
                                    .h(px(108.)),
                            )
                            .child(Button::new(("copy", i), "Copy image").on_click(cx.listener(
                                move |this, _, _, cx| {
                                    if let Some((image, _)) = this.images.get(i) {
                                        cx.write_to_clipboard(ClipboardItem::new_image(image))
                                    }
                                },
                            )))
                            .child(Button::new(("remove", i), "Remove").on_click(cx.listener(
                                move |this, _, _, cx| {
                                    if i < this.images.len() {
                                        this.images.remove(i);
                                        cx.notify()
                                    }
                                },
                            )))
                    })),
            )
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        Button::new("copy-text", "Copy feedback text").on_click(cx.listener(
                            |this, _, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(
                                    this.draft.read(cx).text(cx),
                                ));
                            },
                        )),
                    )
                    .child(
                        Button::new("close", "Discard draft")
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(DismissEvent))),
                    ),
            )
    }
}

#[test]
fn screenshot_limits_precede_decode() {
    let mut header = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    header.extend(4000u32.to_be_bytes());
    header.extend(3000u32.to_be_bytes());
    assert!(bounded_png(&header));
    header[23] += 1;
    assert!(!bounded_png(&header));
    header[23] -= 1;
    header.resize(MAX_BYTES + 1, 0);
    assert!(!bounded_png(&header));
    assert!(!bounded_png(b"plain text"));
}
