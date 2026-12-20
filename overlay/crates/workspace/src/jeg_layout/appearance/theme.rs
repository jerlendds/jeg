//! Named theme colors and personal themes in the short `themes/<name>.json` form.
use anyhow::{Context as _, Result, ensure};
use gpui::{App, Hsla, Rgba};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use settings::{ThemeColorsContent, ThemeStyleContent};
use std::{collections::BTreeMap, path::Path, sync::LazyLock};
use strum::IntoEnumIterator as _;
use theme::{ActiveTheme as _, Theme, ThemeColorField, ThemeRegistry};

/// Names that mean the same thing in every theme, and the theme file keys they
/// set. The first key is the one the name reads.
const TOKENS: &[(&str, &[&str])] = &[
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

/// Names without a native color field. Except for `selection`, they follow a
/// related color, and an override reaches only layout paint and mods.
type Derived = fn(&Theme) -> Hsla;
const DERIVED: &[(&str, Derived)] = &[
    ("selection", |theme| theme.players().local().selection),
    ("input", |theme| theme.colors().border),
    ("accent_foreground", |theme| {
        theme.colors().editor_background
    }),
    ("solid", |theme| theme.colors().text_accent),
    ("solid_foreground", |theme| theme.colors().editor_background),
    ("working", |theme| theme.status().info),
    ("blocked", |theme| theme.status().warning),
    ("done", |theme| theme.status().success),
    ("idle", |theme| theme.status().hint),
    ("unknown", |theme| theme.status().ignored),
];

/// What a translucent window shows through. Without blur these are opaque.
const WINDOW_SURFACES: [&str; 4] = ["background", "canvas", "chrome", "surface"];

/// Theme file keys by their snake_case field name.
static KEYS: LazyLock<BTreeMap<String, String>> = LazyLock::new(|| {
    let schema = schemars::schema_for!(ThemeColorsContent);
    let properties = schema.get("properties").and_then(Value::as_object);
    properties
        .into_iter()
        .flat_map(Map::keys)
        .map(|key| (key.replace('.', "_"), key.clone()))
        .collect()
});

fn keys(name: &str) -> Option<Vec<&'static str>> {
    if let Some((_, keys)) = TOKENS.iter().find(|(token, _)| *token == name) {
        return Some(keys.to_vec());
    }
    let key = KEYS.get(&name.replace('.', "_"))?;
    Some(vec![key.as_str()])
}

fn field(name: &str) -> Option<ThemeColorField> {
    let name = match TOKENS.iter().find(|(token, _)| *token == name) {
        Some((_, keys)) => keys[0].replace('.', "_"),
        None => name.replace('.', "_"),
    };
    ThemeColorField::iter().find(|field| field.as_ref() == name)
}

fn derived(name: &str) -> Option<Derived> {
    let (_, derive) = DERIVED.iter().find(|(token, _)| *token == name)?;
    Some(*derive)
}

pub(super) fn is_color(name: &str) -> bool {
    field(name).is_some() || derived(name).is_some()
}

/// A named color in the current theme.
pub(super) fn color(name: &str, cx: &App) -> Option<Hsla> {
    if let Some(field) = field(name) {
        return Some(cx.theme().colors().color(field));
    }
    let derive = derived(name)?;
    let chosen = super::color_override(name, cx).and_then(hex);
    Some(chosen.map_or_else(|| derive(cx.theme()), Into::into))
}

pub(super) fn hex(value: &str) -> Option<Rgba> {
    matches!(value.len(), 7 | 9)
        .then(|| Rgba::try_from(value).ok())
        .flatten()
}

/// Every named color in the current theme, as `#rrggbb[aa]`.
pub fn tokens(cx: &App) -> BTreeMap<&'static str, String> {
    let names = TOKENS.iter().map(|(name, _)| *name);
    names
        .chain(DERIVED.iter().map(|(name, _)| *name))
        .filter_map(|name| Some((name, to_hex(color(name, cx)?))))
        .collect()
}

fn to_hex(color: Hsla) -> String {
    let color = Rgba::from(color);
    let byte = |value: f32| (value * 255.).round() as u8;
    let [r, g, b, a] = [color.r, color.g, color.b, color.a].map(byte);
    if a == u8::MAX {
        format!("#{r:02x}{g:02x}{b:02x}")
    } else {
        format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
    }
}

pub(super) fn validate_colors(colors: &BTreeMap<String, String>) -> Result<()> {
    for (name, value) in colors {
        ensure!(
            keys(name).is_some() || derived(name).is_some(),
            "unknown theme color {name:?}"
        );
        ensure!(
            hex(value).is_some(),
            "theme color {name:?} must be #rrggbb[aa]"
        );
    }
    Ok(())
}

/// Color overrides as theme style content. `opaque` drops the alpha of window
/// surfaces, for displays that can't blur what is behind them.
pub(super) fn overrides(colors: &BTreeMap<String, String>, opaque: bool) -> ThemeStyleContent {
    let mut style = Map::new();
    set_colors(&mut style, colors, opaque);
    serde_json::from_value(Value::Object(style)).unwrap_or_default()
}

fn set_colors(style: &mut Map<String, Value>, colors: &BTreeMap<String, String>, opaque: bool) {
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
                &value[..7]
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

/// Register a theme file. Zed's own format is also accepted.
pub fn load(registry: &ThemeRegistry, path: &Path, bytes: &[u8]) -> Result<()> {
    let text = std::str::from_utf8(bytes).context("the theme is not UTF-8 text")?;
    let value: Value = settings::parse_json_with_comments(text)?;
    if value.get("themes").is_some() {
        return theme_settings::load_user_theme(registry, bytes);
    }
    let name = path
        .file_stem()
        .and_then(|name| name.to_str())
        .context("the theme file has no name")?;
    registry.insert_themes([palette(name, value).with_context(|| format!("theme {name}"))?]);
    Ok(())
}

fn palette(name: &str, value: Value) -> Result<Theme> {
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
            value.len() == 7 && hex(value).is_some(),
            "{name} must be #rrggbb, not {value:?}"
        );
    }
    validate_colors(&palette.colors)?;

    let background = Rgba::try_from(palette.background.as_str())?;
    let foreground = Rgba::try_from(palette.foreground.as_str())?;
    // Panel colors are steps from the background towards the text.
    let step = |amount: f32| {
        let mix = |from: f32, to: f32| from + (to - from) * amount;
        to_hex(
            Rgba {
                r: mix(background.r, foreground.r),
                g: mix(background.g, foreground.g),
                b: mix(background.b, foreground.b),
                a: 1.,
            }
            .into(),
        )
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

    let lightness = Hsla::from(background).l;
    let content = serde_json::from_value(json!({
        "name": name,
        "appearance": if lightness > 0.5 { "light" } else { "dark" },
        "style": style,
    }))?;
    Ok(theme_settings::refine_theme(&content))
}
