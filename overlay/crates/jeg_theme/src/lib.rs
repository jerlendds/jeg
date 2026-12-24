//! One portable palette expander for the desktop theme registry and Android.
//! All colors crossing the host boundary use #rrggbb or #rrggbbaa (alpha last).
use anyhow::{Context as _, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::{collections::BTreeMap, sync::LazyLock};

pub mod provider;

pub const DARK: &str = "Jeg Dark";
pub const LIGHT: &str = "Jeg Light";
pub const BUILTINS: &[(&str, &[u8])] = &[
    (DARK, include_bytes!("../themes/Jeg Dark.json")),
    (LIGHT, include_bytes!("../themes/Jeg Light.json")),
];

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    Light,
    Dark,
}

pub type Colors = BTreeMap<String, String>;

#[derive(Debug, Deserialize, Serialize)]
pub struct Theme {
    pub name: String,
    pub appearance: Appearance,
    pub style: Map<String, Value>,
    /// Native theme styles have no fields for these symbolic overrides.
    #[serde(skip)]
    pub extra: Colors,
}

/// Names that mean the same thing in every theme, and the theme file keys they
/// set. The first key is the one the name reads.
pub const TOKENS: &[(&str, &[&str])] = &[
    (
        "background",
        &[
            "editor.background",
            "editor.gutter.background",
            "toolbar.background",
            "tab.active_background",
            "terminal.background",
            "terminal.ansi.background",
        ],
    ),
    ("canvas", &["background"]),
    (
        "chrome",
        &[
            "panel.background",
            "title_bar.background",
            "title_bar.inactive_background",
            "tab_bar.background",
            "tab.inactive_background",
            "status_bar.background",
        ],
    ),
    ("surface", &["surface.background"]),
    ("popover", &["elevated_surface.background"]),
    ("raised", &["element.background"]),
    ("hover", &["element.hover", "ghost_element.hover"]),
    ("selected", &["element.selected", "ghost_element.selected"]),
    ("border", &["border", "pane_group.border"]),
    (
        "foreground",
        &["text", "editor.foreground", "terminal.foreground"],
    ),
    ("muted", &["text.muted", "icon.muted"]),
    ("dim", &["text.placeholder", "text.disabled"]),
    (
        "accent",
        &[
            "text.accent",
            "icon.accent",
            "border.focused",
            "border.selected",
        ],
    ),
    ("ansi0", &["terminal.ansi.black"]),
    ("ansi1", &["terminal.ansi.red"]),
    ("ansi2", &["terminal.ansi.green"]),
    ("ansi3", &["terminal.ansi.yellow"]),
    ("ansi4", &["terminal.ansi.blue"]),
    ("ansi5", &["terminal.ansi.magenta"]),
    ("ansi6", &["terminal.ansi.cyan"]),
    ("ansi7", &["terminal.ansi.white"]),
    ("ansi8", &["terminal.ansi.bright_black"]),
    ("ansi9", &["terminal.ansi.bright_red"]),
    ("ansi10", &["terminal.ansi.bright_green"]),
    ("ansi11", &["terminal.ansi.bright_yellow"]),
    ("ansi12", &["terminal.ansi.bright_blue"]),
    ("ansi13", &["terminal.ansi.bright_magenta"]),
    ("ansi14", &["terminal.ansi.bright_cyan"]),
    ("ansi15", &["terminal.ansi.bright_white"]),
];

/// Synthetic roles read one of the native fields unless overridden.
pub const DERIVED: &[(&str, &str)] = &[
    ("selection", "selection"),
    ("input", "border"),
    ("accent_foreground", "editor.background"),
    ("solid", "text.accent"),
    ("solid_foreground", "editor.background"),
    ("working", "info"),
    ("blocked", "warning"),
    ("done", "success"),
    ("idle", "hint"),
    ("unknown", "ignored"),
];

pub fn derived(name: &str) -> Option<&'static str> {
    DERIVED
        .iter()
        .find(|(role, _)| *role == name)
        .map(|(_, source)| *source)
}

/// Both adapters read every role from the same source key.
pub fn sources() -> impl Iterator<Item = (&'static str, &'static str)> {
    TOKENS
        .iter()
        .map(|(role, fields)| (*role, fields[0]))
        .chain(DERIVED.iter().copied())
}

const WINDOW_SURFACES: [&str; 4] = ["background", "canvas", "chrome", "surface"];

/// The pinned editor's ThemeColorsContent schema. The desktop parity test
/// checks this list, so mobile does not have to build the editor to validate a file.
pub const NATIVE_FIELDS: &str = include_str!("native_fields.txt");
static KEYS: LazyLock<BTreeMap<String, &'static str>> = LazyLock::new(|| {
    NATIVE_FIELDS
        .lines()
        .map(|key| (key.replace('.', "_"), key))
        .collect()
});

pub fn keys(name: &str) -> Option<Vec<&'static str>> {
    if let Some((_, keys)) = TOKENS.iter().find(|(token, _)| *token == name) {
        return Some(keys.to_vec());
    }
    let key = KEYS.get(&name.replace('.', "_"))?;
    Some(vec![*key])
}

pub fn is_hex(value: &str) -> bool {
    matches!(value.len(), 7 | 9)
        && value.starts_with('#')
        && value.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit)
}

pub fn validate_colors(colors: &BTreeMap<String, String>) -> Result<()> {
    for (name, value) in colors {
        ensure!(
            keys(name).is_some() || derived(name).is_some(),
            "unknown theme color {name:?}"
        );
        ensure!(is_hex(value), "theme color {name:?} must be #rrggbb[aa]");
    }
    Ok(())
}

pub fn set_colors(style: &mut Map<String, Value>, colors: &BTreeMap<String, String>, opaque: bool) {
    // Exact field names win over the broader tokens, whatever their order.
    let is_token = |name: &str| TOKENS.iter().any(|(token, _)| *token == name);
    let (tokens, fields): (Vec<_>, Vec<_>) = colors.iter().partition(|(name, _)| is_token(name));
    for (name, value) in tokens.into_iter().chain(fields) {
        if name == "selection" {
            let players = style.entry("players").or_insert_with(|| json!([{}]));
            players[0]["selection"] = value.as_str().into();
        }
        for key in keys(name).into_iter().flatten() {
            let value = if opaque && is_window_surface(key) {
                value.get(..7).unwrap_or(value)
            } else {
                value
            };
            style.insert(key.to_owned(), value.into());
        }
    }
}

fn is_window_surface(key: &str) -> bool {
    WINDOW_SURFACES
        .iter()
        .filter_map(|token| keys(token))
        .any(|keys| keys.contains(&key))
}

#[derive(Deserialize)]
struct Palette {
    background: String,
    foreground: String,
    selection: String,
    #[serde(default)]
    cursor: Option<String>,
    ansi: [String; 16],
    #[serde(default)]
    colors: BTreeMap<String, String>,
}

/// A Zed family has named members. A compact Jeg file takes its name
/// from the file stem. Comments and trailing commas work in both formats.
pub fn parse(name: &str, bytes: &[u8]) -> Result<Vec<Theme>> {
    let value: Value = serde_json_lenient::from_slice(bytes).context("invalid theme JSON")?;
    let themes: Vec<Theme> = if let Some(members) = value.get("themes") {
        serde_json::from_value(members.clone()).context("invalid theme family")?
    } else {
        vec![expand(name, value).with_context(|| format!("theme {name}"))?]
    };
    ensure!(!themes.is_empty(), "empty theme family");
    for theme in &themes {
        ensure!(!theme.name.trim().is_empty(), "missing theme name");
    }
    Ok(themes)
}

pub fn expand(name: &str, value: Value) -> Result<Theme> {
    let palette: Palette = serde_json::from_value(value)?;
    let named = [
        ("background", &palette.background),
        ("foreground", &palette.foreground),
        ("selection", &palette.selection),
    ];
    let named = named
        .into_iter()
        .chain(palette.cursor.as_ref().map(|cursor| ("cursor", cursor)))
        .chain(palette.ansi.iter().map(|color| ("ansi", color)));
    for (name, value) in named {
        ensure!(
            value.len() == 7 && is_hex(value),
            "{name} must be #rrggbb, not {value:?}"
        );
    }
    validate_colors(&palette.colors)?;

    let rgb = |value: &str| -> Result<[u8; 3]> {
        Ok([
            u8::from_str_radix(&value[1..3], 16)?,
            u8::from_str_radix(&value[3..5], 16)?,
            u8::from_str_radix(&value[5..7], 16)?,
        ])
    };
    let background = rgb(&palette.background)?;
    let foreground = rgb(&palette.foreground)?;
    let step = |amount: f32| {
        let mix = |i: usize| {
            let (from, to) = (background[i] as f32, foreground[i] as f32);
            (from + (to - from) * amount).round() as u8
        };
        format!("#{:02x}{:02x}{:02x}", mix(0), mix(1), mix(2))
    };
    let ansi = |index: usize| palette.ansi[index].as_str();
    let (muted, dim, border, line) = (step(0.65), step(0.45), step(0.16), step(0.1));
    let text = palette.foreground.as_str();
    let cursor = palette.cursor.as_deref().unwrap_or(text);
    let accent = ansi(4);
    let clear = "#00000000";
    let faint = |color: &str, alpha: &str| format!("{color}{alpha}");

    let mut style = Map::new();
    style.insert(
        "players".into(),
        json!([{ "cursor": cursor, "background": cursor, "selection": palette.selection }]),
    );
    for (color, keys) in [
        (
            clear,
            &[
                "border.transparent",
                "ghost_element.background",
                "ghost_element.disabled",
                "scrollbar.thumb.border",
                "scrollbar.track.background",
                "scrollbar.track.border",
            ][..],
        ),
        (
            &line,
            &["border.variant", "border.disabled", "editor.wrap_guide"],
        ),
        (
            &border,
            &[
                "element.active",
                "ghost_element.active",
                "editor.active_wrap_guide",
            ],
        ),
        (
            &step(0.05),
            &[
                "element.disabled",
                "editor.subheader.background",
                "editor.active_line.background",
            ],
        ),
        (&step(0.08), &["editor.highlighted_line.background"]),
        (
            text,
            &[
                "icon",
                "editor.active_line_number",
                "terminal.bright_foreground",
            ],
        ),
        (&muted, &["terminal.dim_foreground"]),
        (
            &dim,
            &[
                "icon.placeholder",
                "icon.disabled",
                "editor.line_number",
                "editor.invisible",
            ],
        ),
        (
            accent,
            &[
                "pane.focused_border",
                "panel.focused_border",
                "link_text.hover",
            ],
        ),
        (
            &faint(accent, "1a"),
            &["editor.document_highlight.read_background"],
        ),
        (
            &faint(accent, "33"),
            &["editor.document_highlight.write_background"],
        ),
        (&faint(accent, "40"), &["drop_target.background"]),
        (&faint(ansi(3), "66"), &["search.match_background"]),
        (&faint(text, "33"), &["scrollbar.thumb.background"]),
        (&faint(text, "4d"), &["scrollbar.thumb.hover_background"]),
        (&palette.selection, &["element.selection_background"]),
        (ansi(1), &["version_control.deleted"]),
        (ansi(2), &["version_control.added"]),
        (ansi(3), &["version_control.modified"]),
    ] {
        for key in keys {
            style.insert((*key).to_owned(), color.into());
        }
    }
    for (token, color) in [
        ("background", palette.background.clone()),
        ("canvas", step(0.02)),
        ("chrome", step(0.04)),
        ("surface", step(0.04)),
        ("popover", step(0.06)),
        ("raised", step(0.08)),
        ("hover", step(0.1)),
        ("selected", step(0.14)),
        ("foreground", palette.foreground.clone()),
        ("muted", muted.clone()),
        ("dim", dim.clone()),
        ("accent", accent.to_owned()),
        ("border", border),
    ] {
        for key in keys(token).into_iter().flatten() {
            style.insert(key.to_owned(), color.as_str().into());
        }
    }
    for (index, color) in palette.ansi.iter().enumerate() {
        for key in keys(&format!("ansi{index}")).into_iter().flatten() {
            style.insert(key.to_owned(), color.as_str().into());
            if index < 8 {
                let dimmed = key.replace("ansi.", "ansi.dim_");
                style.insert(dimmed, faint(color, "b3").into());
            }
        }
    }
    for (status, color) in [
        ("error", ansi(1)),
        ("deleted", ansi(1)),
        ("warning", ansi(3)),
        ("modified", ansi(3)),
        ("success", ansi(2)),
        ("created", ansi(2)),
        ("info", ansi(4)),
        ("renamed", ansi(4)),
        ("conflict", ansi(5)),
        ("hint", &dim),
        ("predictive", &dim),
        ("hidden", &dim),
        ("ignored", &dim),
        ("unreachable", &dim),
    ] {
        style.insert(status.into(), color.into());
        style.insert(format!("{status}.background"), faint(color, "1a").into());
        style.insert(format!("{status}.border"), faint(color, "4d").into());
    }
    let syntax: Map<String, Value> = [
        ("comment", dim.as_str()),
        ("punctuation", muted.as_str()),
        ("operator", ansi(6)),
        ("keyword", ansi(5)),
        ("string", ansi(2)),
        ("string.escape", ansi(6)),
        ("number", ansi(3)),
        ("boolean", ansi(3)),
        ("constant", ansi(3)),
        ("function", ansi(4)),
        ("type", ansi(6)),
        ("constructor", ansi(4)),
        ("tag", ansi(1)),
        ("attribute", ansi(3)),
        ("property", ansi(1)),
        ("variable", text),
        ("title", ansi(4)),
        ("link_uri", ansi(6)),
    ]
    .into_iter()
    .map(|(name, color)| (name.to_owned(), json!({ "color": color })))
    .collect();
    style.insert("syntax".into(), Value::Object(syntax));
    set_colors(&mut style, &palette.colors, false);

    let extra = palette
        .colors
        .into_iter()
        .filter(|(name, _)| name != "selection" && derived(name).is_some())
        .collect();
    // HSL lightness is (min + max) / 2. Use the byte sum to avoid a
    // platform-dependent rounding decision at exactly 50 percent.
    let light = u16::from(*background.iter().min().unwrap())
        + u16::from(*background.iter().max().unwrap())
        > 255;
    Ok(Theme {
        name: name.into(),
        appearance: if light {
            Appearance::Light
        } else {
            Appearance::Dark
        },
        style,
        extra,
    })
}

#[cfg(test)]
mod tests;
