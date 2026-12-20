use super::{
    Mods,
    catalog::{self, Permission},
    errors, runtime,
};
use gpui::{AppContext as _, Context, Entity, WeakEntity, Window};
use regex::{Regex, RegexBuilder};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{path::Path, sync::LazyLock};
use terminal::{MaybeNavigationTarget, Terminal};
use terminal_view::TerminalView;
use workspace::Workspace;

#[derive(Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Pass,
    Handled,
}

#[derive(Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum Kind {
    File,
    Url,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    kind: Kind,
    #[serde(deserialize_with = "pattern")]
    pattern: Regex,
    pub action: Option<Action>,
}

fn pattern<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Regex, D::Error> {
    RegexBuilder::new(&String::deserialize(d)?)
        .size_limit(128 * 1024)
        .build()
        .map_err(serde::de::Error::custom)
}
impl PartialEq for Rule {
    fn eq(&self, other: &Self) -> bool {
        self.kind == other.kind
            && self.pattern.as_str() == other.pattern.as_str()
            && self.action == other.action
    }
}
impl Eq for Rule {}

fn order(node: &Value, ids: &mut Vec<String>) {
    if node["hidden"] == true {
        return;
    }
    if let Some(id) = node["content"]["mod"].as_str() {
        if !ids.iter().any(|seen| seen == id) {
            ids.push(id.into())
        }
    }
    if let Some(children) = node["children"].as_array() {
        for child in children {
            order(child, ids)
        }
    }
}

static POSITION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r"(?:[:#]L?([1-9][0-9]*)(?:(?:[:,]C?|C)([1-9][0-9]*))?(?:-L?([1-9][0-9]*)(?:(?:[:,]C?|C)([1-9][0-9]*))?)?|\(([1-9][0-9]*), *([1-9][0-9]*)\))$"
).unwrap()
});

fn file(text: &str, cwd: Option<&Path>, remote: bool) -> Value {
    let network = text.starts_with("\\\\") || text.starts_with("//");
    let verify = |s: &str| {
        if remote || network || s.is_empty() {
            return None;
        }
        let path = Path::new(s);
        let path = if path.is_absolute() {
            path.to_owned()
        } else {
            cwd.filter(|dir| dir.is_absolute())?.join(path)
        };
        path.canonicalize().ok()
    };
    let mut path = text;
    let mut verified = verify(path);
    let mut anchor = Value::Null;
    if verified.is_none() {
        path = workspace::path_link::sanitize_path_text(text);
        verified = verify(path);
        if verified.is_none()
            && let Some(m) = POSITION.captures(path)
        {
            let number = |i| m.get(i).and_then(|n| n.as_str().parse::<u32>().ok());
            anchor = json!({"line":number(1).or(number(5)),"column":number(2).or(number(6)),
                "endLine":number(3),"endColumn":number(4)});
            path = &path[..m.get(0).unwrap().start()];
            verified = verify(path);
        }
    }
    json!({"kind":"file","path":path,"verified":verified,"anchor":anchor})
}

fn address_matches(original: &str, machine: &str, id: u64, live: bool) -> bool {
    live && original == format!("jeg-terminal://{machine}/{id}")
}

fn dispatch(
    rules: &[Rule],
    url: bool,
    original: &str,
    mut invoke: impl FnMut(usize) -> anyhow::Result<String>,
) -> anyhow::Result<bool> {
    for (index, rule) in rules.iter().enumerate() {
        if (rule.kind == Kind::Url) != url || !rule.pattern.is_match(original) {
            continue;
        }
        match rule.action {
            Some(Action::Pass) => continue,
            Some(Action::Handled) => return Ok(true),
            None => {
                if invoke(index)? == "handled" {
                    return Ok(true);
                }
            }
        }
    }
    Ok(false)
}

fn allowed(original: &str, url: bool, remote: bool) -> bool {
    if original.chars().any(char::is_control) {
        return false;
    }
    if url
        && !url::Url::parse(original).is_ok_and(|u| {
            matches!(
                u.scheme(),
                "http"
                    | "https"
                    | "mailto"
                    | "ftp"
                    | "ssh"
                    | "git"
                    | "gemini"
                    | "gopher"
                    | "ipfs"
                    | "ipns"
                    | "magnet"
                    | "news"
                    | "zed"
            )
        })
    {
        return false;
    }
    if let Some(uri) = original.strip_prefix("file://")
        && !uri.starts_with('/')
        && !uri.starts_with("localhost/")
        && !remote
    {
        return false;
    }
    true
}

pub(super) fn open(
    target: &MaybeNavigationTarget,
    original: &str,
    terminal: &Entity<Terminal>,
    workspace: &WeakEntity<Workspace>,
    window: &mut Window,
    cx: &mut Context<TerminalView>,
) -> bool {
    let Some(ws) = workspace.upgrade() else {
        return false;
    };
    let project = ws.read(cx).project();
    let remote = terminal.read(cx).is_remote_terminal() || !project.read(cx).is_local();
    let machine = if remote {
        format!("remote-{}", project.entity_id().as_u64())
    } else {
        "local".into()
    };
    if original.to_ascii_lowercase().starts_with("jeg-terminal:") {
        // Only live views in the same machine and workspace can be activated.
        let destination = ws.read(cx).items_of_type::<TerminalView>(cx).find(|view| {
            if view.entity_id() == cx.entity_id() {
                return false;
            }
            let candidate = view.read(cx).terminal();
            if candidate.read(cx).is_remote_terminal() != terminal.read(cx).is_remote_terminal() {
                return false;
            }
            address_matches(
                original,
                &machine,
                candidate.entity_id().as_u64(),
                candidate
                    .read(cx)
                    .task()
                    .is_none_or(|task| task.status == terminal::TaskStatus::Running),
            )
        });
        if let Some(view) = destination {
            cx.defer_in(window, move |_, window, cx| {
                ws.update(cx, |ws, cx| {
                    ws.activate_item(&view, true, false, window, cx);
                });
            });
        }
        return true;
    }
    let url = matches!(target, MaybeNavigationTarget::Url(_));
    if !allowed(original, url, remote) {
        return true;
    }
    let mut ids = Vec::new();
    order(&workspace::jeg_layout::authored(cx)["root"], &mut ids);
    let registry = cx.global::<Mods>().0.read(cx);
    let mods: Vec<_> = ids
        .iter()
        .filter_map(|id| registry.mods.get(id))
        .filter(|m| m.allows(Permission::TerminalLinks))
        .cloned()
        .collect();
    if mods.is_empty() {
        return false;
    }
    let mut cwd = terminal.read(cx).working_directory();
    let resolved = match target {
        MaybeNavigationTarget::Url(url) => json!({"kind":"url","url":url}),
        MaybeNavigationTarget::PathLike(p) => {
            cwd = p.working_directory.clone().or(cwd);
            // Zed already decoded the URI using the project's path style.
            // Preserve a fragment that URL-to-path conversion discards.
            let mut path = p.maybe_path.clone();
            if original.starts_with("file://")
                && let Some((_, fragment)) = original.split_once('#')
            {
                path.push('#');
                path.push_str(fragment);
            }
            file(&path, cwd.as_deref(), remote)
        }
    };
    let pane = ws
        .read(cx)
        .pane_for_item_id(cx.entity_id())
        .map(|p| p.entity_id().as_u64());
    let source = json!({"terminal":terminal.entity_id().as_u64(),"machine":machine,"cwd":cwd,
        "pane":pane,"tab":cx.entity_id().as_u64(),"workspace":ws.entity_id().as_u64()});
    let original = original.to_owned();
    let target = target.clone();
    let workspace = workspace.clone();
    cx.spawn_in(window, async move |view, cx| {
        for m in mods {
            if !m.still_authorized(paths::config_dir()) {
                continue;
            }
            let input = json!({"original":original,"source":source,"target":resolved});
            let definition = m.clone();
            let text = original.clone();
            let result = cx
                .background_spawn(async move {
                    dispatch(&definition.manifest.links, url, &text, |index| {
                        let code = definition
                            .source
                            .as_ref()
                            .and_then(|s| s.link())
                            .ok_or_else(|| anyhow::anyhow!("missing link.js"))?;
                        let mut input = input.clone();
                        input["rule"] = json!(index);
                        runtime::link(code, Some(&input.to_string()))
                    })
                })
                .await;
            if !m.still_authorized(paths::config_dir()) {
                continue;
            }
            let _ = view.update_in(cx, |_, _, cx| {
                errors::set(
                    &catalog::mod_file(&m.id, "link.js"),
                    result.as_ref().err().map(|e| format!("{e:#}")),
                    cx,
                );
            });
            if matches!(result, Ok(true)) {
                return;
            }
        }
        let _ = view.update_in(cx, |terminal, window, cx| {
            terminal_view::open_terminal_target(&workspace, terminal, &target, window, cx);
        });
    })
    .detach();
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordered_once_and_hidden_skipped() {
        let mut ids = vec![];
        order(
            &json!({"children":[{"content":{"mod":"z"}},{"hidden":true,"content":{"mod":"x"}},
            {"children":[{"content":{"mod":"a"}},{"content":{"mod":"z"}}]}]}),
            &mut ids,
        );
        assert_eq!(ids, ["z", "a"]);
        assert!(serde_json::from_value::<Rule>(json!({"kind":"file","pattern":"["})).is_err());
    }

    #[test]
    fn both_manifest_formats_route_the_same_links() -> anyhow::Result<()> {
        for source in [
            r#"{"permissions":["terminal.links"],"links":[{"kind":"file","pattern":"png$"}]}"#,
            r#"{"link_handlers":[{"kind":"file","pattern":"png$"}]}"#,
        ] {
            let rules = catalog::parse_manifest("demo", source)?.links;
            assert!(dispatch(&rules, false, "/tmp/image.png", |index| {
                assert_eq!(index, 0);
                Ok("handled".into())
            })?);
            assert!(!dispatch(
                &rules,
                true,
                "https://example.org/image.png",
                |_| panic!()
            )?);
        }
        Ok(())
    }

    #[test]
    fn rules_pass_and_stop_in_order() {
        let rules: Vec<Rule> = serde_json::from_value(json!([
            {"kind":"file","pattern":"."},{"kind":"url","pattern":"example"},
            {"kind":"url","pattern":"example"},{"kind":"url","pattern":".","action":"handled"}
        ]))
        .unwrap();
        let mut called = vec![];
        assert!(
            dispatch(&rules, true, "https://example.org", |i| {
                called.push(i);
                Ok(if i == 1 { "pass" } else { "handled" }.into())
            })
            .unwrap()
        );
        assert_eq!(called, [1, 2]);
        assert!(!dispatch(&rules[..2], true, "https://other.org", |_| panic!()).unwrap());
        assert!(
            dispatch(&rules, true, "https://example.org", |_| anyhow::bail!(
                "failure"
            ))
            .is_err()
        );
    }

    #[test]
    fn only_live_machine_qualified_addresses() {
        let address = "jeg-terminal://local/12";
        assert!(address_matches(address, "local", 12, true));
        assert!(!address_matches(address, "remote-1", 12, true));
        assert!(!address_matches(address, "local", 12, false));
        assert!(!address_matches("12", "local", 12, true));
    }

    #[test]
    fn unsafe_targets_never_fall_through() {
        assert!(!allowed("javascript:alert(1)", true, false));
        assert!(!allowed("file://other/tmp/a", false, false));
        assert!(allowed("file:///tmp/a#L3", false, false));
        assert!(allowed("https://example.org", true, false));
    }

    #[test]
    fn diagnostic_and_range() {
        let value = file("src/a.rs:12:5:", None, true);
        assert_eq!(value["path"], "src/a.rs");
        assert_eq!(value["anchor"]["column"], 5);
        let value = file("a.rs#L9C3-L11C7", None, true);
        assert_eq!(value["anchor"]["endColumn"], 7);
        assert_eq!(file("a.rs(4, 7)", None, true)["anchor"]["line"], 4);
    }

    #[test]
    fn never_verify_network_or_remote() {
        let here = std::env::current_dir().unwrap();
        assert!(file(".", Some(&here), true)["verified"].is_null());
        for path in [
            r"\\wsl$\Ubuntu\src\a.rs:3",
            r"\\server\share\a.rs:3",
            "//server/share/a.rs:3",
        ] {
            let value = file(path, Some(&here), false);
            assert!(value["verified"].is_null());
            assert_eq!(value["anchor"]["line"], 3);
        }
    }

    #[cfg(unix)]
    #[test]
    fn literal_precedes_position() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("literal:45"), "").unwrap();
        let value = file("literal:45", Some(root.path()), false);
        assert!(value["verified"].is_string());
        assert!(value["anchor"].is_null());
    }

    #[test]
    fn probe_does_not_call_and_deadline_interrupts() {
        let script = "export function handleLink(x){if(!x)throw Error(); return x.rule===0?'pass':'handled'}";
        assert!(runtime::link(script, None).is_ok());
        assert_eq!(
            runtime::link(script, Some(r#"{"rule":0}"#)).unwrap(),
            "pass"
        );
        assert_eq!(runtime::link(script, Some("{}")).unwrap(), "handled");
        assert!(runtime::link("export const handleLink=42", None).is_err());
        for body in ["throw Error()", "return 'open'", "while(true){}"] {
            let code = format!("export function handleLink(){{{body}}}");
            assert!(runtime::link(&code, Some("{}")).is_err());
        }
    }
}
