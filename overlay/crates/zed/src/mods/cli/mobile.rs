//! Private CLI bridge for the paired Android editor. Never edit a desktop buffer.
use anyhow::{Context, Result, ensure};
use language::ToOffset;
use serde_json::{Value, json};
use std::path::PathBuf;
use workspace::Workspace;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Query {
    path: PathBuf,
    offset: usize,
    feature: String,
}

pub(super) async fn query(
    args: &str,
    window_id: Option<&str>,
    cx: &mut gpui::AsyncApp,
) -> Result<Value> {
    let Query {
        path,
        offset,
        feature,
    } = serde_json::from_str(args)?;
    ensure!(path.is_absolute(), "Expected an absolute file path");
    let (project, file) = cx
        .update(|cx| {
            cx.windows().into_iter().find_map(|handle| {
                if window_id.is_some_and(|id| id != handle.window_id().as_u64().to_string()) {
                    return None;
                }
                handle
                    .update(cx, |_, window, cx| {
                        let owner = Workspace::for_window(window, cx)?;
                        let project = owner.read(cx).project().clone();
                        let model = project.read(cx);
                        if !model.is_local() {
                            return None;
                        }
                        let file = model.find_project_path(&path, cx)?;
                        Some((project, file))
                    })
                    .ok()
                    .flatten()
            })
        })
        .context("Open the containing project in desktop Jeg")?;
    let text = cx
        .background_executor()
        .spawn(async move {
            ensure!(
                path.is_file() && path.metadata()?.len() <= 524288,
                "Expected a small source file"
            );
            Ok::<_, anyhow::Error>(std::fs::read_to_string(path)?.replace("\r\n", "\n"))
        })
        .await?;
    ensure!(text.is_char_boundary(offset), "Invalid cursor position");
    let buffer = project.update(cx, |p, cx| p.open_buffer(file, cx)).await?;
    let registration = project.update(cx, |p, cx| {
        p.register_buffer_with_language_servers(&buffer, cx)
    });
    // A newly opened buffer needs to survive server startup and subsequent queries.
    let keep = buffer.clone();
    cx.spawn(async move |cx| {
        cx.background_executor()
            .timer(std::time::Duration::from_secs(45))
            .await;
        drop((registration, keep));
    })
    .detach();
    let servers = cx.update(|cx| project.read(cx).lsp_store());
    let mut ready = false;
    for _ in 0..30 {
        ready = servers.update(cx, |store, cx| {
            buffer.update(cx, |b, cx| {
                store
                    .running_language_servers_for_local_buffer(b, cx)
                    .next()
                    .is_some()
            })
        });
        if ready {
            break;
        }
        cx.background_executor()
            .timer(std::time::Duration::from_millis(100))
            .await;
    }
    ensure!(
        ready,
        "No language server ready. Check the file's language server in desktop Jeg and retry."
    );
    let snapshot = cx.update(|cx| buffer.read(cx).snapshot());
    ensure!(
        snapshot.text() == text,
        "Desktop buffer differs from disk. Save or reload it first."
    );
    let result = match feature.as_str() {
        "hover" => {
            let hovers = project
                .update(cx, |p, cx| p.hover(&buffer, offset, cx))
                .await
                .unwrap_or_default();
            let info = hovers
                .into_iter()
                .flat_map(|h| h.contents)
                .map(|b| b.text)
                .collect::<Vec<_>>()
                .join("\n\n");
            json!({"info":info.chars().take(12000).collect::<String>()})
        }
        "diagnostics" => {
            let items = snapshot
                .diagnostics_in_range::<_, usize>(0..text.len(), false)
                .take(100)
                .map(|d| {
                    json!({"offset":snapshot.offset_to_offset_utf16(d.range.start).0,
                    "label":format!("{} · {}",snapshot.offset_to_point(d.range.start).row+1,
                    d.diagnostic.message.as_ref().chars().take(400).collect::<String>())})
                })
                .collect::<Vec<_>>();
            json!({"items":items})
        }
        "complete" => {
            // LSP CompletionTriggerKind.Invoked, an explicit user request.
            let context: editor::CompletionContext =
                serde_json::from_value(json!({"triggerKind":1}))?;
            let responses = project
                .update(cx, |p, cx| p.completions(&buffer, offset, context, cx))
                .await?;
            let items = responses
                .into_iter()
                .flat_map(|response| response.completions)
                .filter_map(|item| {
                    // Some servers mark every replacement as snippet-formatted.
                    // Only offer text that can be inserted literally on Android.
                    if item.new_text.len() > 4096
                        || (item.is_snippet() && item.new_text.contains(['$', '\\']))
                    {
                        return None;
                    }
                    let start = item.replace_range.start.to_offset(&snapshot);
                    let end = item.replace_range.end.to_offset(&snapshot);
                    if start > offset || end < offset || end > text.len() {
                        return None;
                    }
                    // Member completions can replace the access operator too
                    // (e.g. label "count", edit ".count" replacing ".").
                    let prefix = text[start..offset].to_lowercase();
                    if !item.new_text.to_lowercase().starts_with(&prefix)
                        && !item.label.text.to_lowercase().contains(&prefix)
                    {
                        return None;
                    }
                    Some(json!({
                        "label":item.label.text.chars().take(160).collect::<String>(),
                        "text":item.new_text,
                        "start":snapshot.offset_to_offset_utf16(start).0,
                        "end":snapshot.offset_to_offset_utf16(end).0,
                    }))
                })
                .take(50)
                .collect::<Vec<_>>();
            json!({"items":items})
        }
        _ => anyhow::bail!("Unknown language feature"),
    };
    ensure!(
        cx.update(|cx| buffer.read(cx).text() == text),
        "Desktop buffer changed. Retry."
    );
    Ok(result)
}
