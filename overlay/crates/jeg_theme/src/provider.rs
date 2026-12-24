//! Resolved colors for clients without the desktop theme registry.
use super::{Appearance, BUILTINS, Colors, Theme, is_hex, parse, sources};
use anyhow::{Context as _, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::LazyLock;

/// The native style fields read by the portable provider. Regenerate from
/// `native_color_defaults_match_the_pinned_editor` when the upstream pin moves.
pub const NATIVE_DEFAULTS: &str = include_str!("native_defaults.json");

#[derive(Deserialize)]
struct Defaults {
    dark: Colors,
    light: Colors,
}

static FALLBACK: LazyLock<Defaults> = LazyLock::new(|| {
    serde_json::from_str(NATIVE_DEFAULTS).expect("checked against the desktop theme registry")
});

/// The exact payload returned by the `theme` snapshot in both JS runtimes.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub struct Snapshot {
    pub name: String,
    pub appearance: Appearance,
    pub colors: Colors,
}

/// Keep native fields distinct from the semantic UI colors. A Zed theme can
/// intentionally use different backgrounds for the editor and terminal.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub struct Resolved {
    #[serde(flatten)]
    pub snapshot: Snapshot,
    pub cursor: String,
    pub terminal_background: String,
    pub terminal_foreground: String,
    pub editor_foreground: String,
    pub gutter: String,
    pub line_number: String,
    pub error: String,
    pub syntax: Colors,
}

fn normalize(value: &str) -> Result<String> {
    // Zed also accepts the short CSS forms in its native theme families.
    let value = value.trim();
    let mut hex = if matches!(value.len(), 4 | 5) && value.starts_with('#') {
        let mut s = String::from("#");
        for c in value[1..].chars() {
            s.push(c);
            s.push(c);
        }
        s
    } else {
        value.to_owned()
    };
    ensure!(is_hex(&hex), "expected #rgb, #rgba, #rrggbb or #rrggbbaa");
    hex.make_ascii_lowercase();
    if hex.len() == 9 && hex.ends_with("ff") {
        hex.truncate(7);
    }
    Ok(hex)
}

static BUILTIN_THEMES: LazyLock<Vec<Theme>> = LazyLock::new(|| {
    BUILTINS
        .iter()
        .flat_map(|(name, bytes)| {
            parse(name, bytes).expect("bundled palette is validated in tests")
        })
        .collect()
});

pub fn builtin(appearance: Appearance) -> Resolved {
    BUILTIN_THEMES
        .iter()
        .find(|theme| theme.appearance == appearance)
        .and_then(|theme| theme.resolve().ok())
        .expect("both light and dark themes are bundled")
}

impl Theme {
    pub fn resolve(&self) -> Result<Resolved> {
        let base = match self.appearance {
            Appearance::Light => &FALLBACK.light,
            Appearance::Dark => &FALLBACK.dark,
        };
        let field = |key: &str| -> Result<String> {
            let raw = match key {
                "selection" | "cursor" => self
                    .style
                    .get("players")
                    .and_then(|players| players.get(0))
                    .and_then(|local| local.get(key)),
                _ => self.style.get(key),
            };
            match raw {
                None | Some(Value::Null) => base
                    .get(key)
                    .cloned()
                    .with_context(|| format!("missing {key}")),
                Some(value) => normalize(value.as_str().unwrap_or_default())
                    .with_context(|| format!("invalid {key} color")),
            }
        };
        let colors: Colors = sources()
            .map(|(role, key)| {
                let value = match self.extra.get(role) {
                    Some(custom) => {
                        normalize(custom).with_context(|| format!("invalid {role} color"))?
                    }
                    None => field(key)?,
                };
                Ok((role.to_owned(), value))
            })
            .collect::<Result<_>>()?;
        let mut syntax = Colors::new();
        for (token, fallback) in [
            ("comment", "dim"),
            ("string", "ansi2"),
            ("keyword", "ansi5"),
            ("number", "ansi3"),
        ] {
            let raw = self
                .style
                .get("syntax")
                .and_then(|v| v.get(token))
                .and_then(|v| v.get("color"))
                .and_then(Value::as_str)
                .unwrap_or(&colors[fallback]);
            syntax.insert(
                token.to_owned(),
                normalize(raw).with_context(|| format!("invalid syntax color for {token}"))?,
            );
        }
        Ok(Resolved {
            snapshot: Snapshot {
                name: self.name.clone(),
                appearance: self.appearance,
                colors,
            },
            cursor: field("cursor")?,
            terminal_background: field("terminal.background")?,
            terminal_foreground: field("terminal.foreground")?,
            editor_foreground: field("editor.foreground")?,
            gutter: field("editor.gutter.background")?,
            line_number: field("editor.line_number")?,
            error: field("error")?,
            syntax,
        })
    }
}
