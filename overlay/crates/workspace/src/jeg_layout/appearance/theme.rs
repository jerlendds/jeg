//! Adapt the live desktop theme, including the active layout and settings,
//! to the same semantic colors used by Android and QuickJS.
use anyhow::{Context as _, Result};
use gpui::{App, Hsla, Rgba};
pub(super) use jeg_theme::validate_colors;
use serde_json::{Map, Value};
use settings::ThemeStyleContent;
use std::{collections::BTreeMap, path::Path};
use strum::IntoEnumIterator as _;
use theme::{ActiveTheme as _, Theme, ThemeColorField, ThemeRegistry};

fn field(key: &str) -> Option<ThemeColorField> {
    let name = key.replace('.', "_");
    ThemeColorField::iter().find(|field| field.as_ref() == name)
}

pub(super) fn is_color(name: &str) -> bool {
    jeg_theme::keys(name).is_some() || jeg_theme::derived(name).is_some()
}

/// Resolve the token once. Native "background" and semantic "background"
/// deliberately refer to the canvas and the editor respectively.
fn source_color(key: &str, theme: &Theme) -> Option<Hsla> {
    Some(match key {
        "selection" => theme.players().local().selection,
        "info" => theme.status().info,
        "warning" => theme.status().warning,
        "success" => theme.status().success,
        "hint" => theme.status().hint,
        "ignored" => theme.status().ignored,
        _ => theme.colors().color(field(key)?),
    })
}

fn resolved(name: &str, source: &str, cx: &App) -> Option<Hsla> {
    let theme = cx.theme();
    if jeg_theme::derived(name).is_some() {
        let custom = super::color_override(name, cx)
            .or_else(|| theme.jeg_colors.get(name).map(String::as_str));
        if let Some(color) = custom.and_then(hex) {
            return Some(color.into());
        }
    }
    source_color(source, theme)
}

pub(super) fn color(name: &str, cx: &App) -> Option<Hsla> {
    let key = jeg_theme::derived(name).or_else(|| jeg_theme::keys(name)?.first().copied())?;
    resolved(name, key, cx)
}

pub(super) fn hex(value: &str) -> Option<Rgba> {
    jeg_theme::is_hex(value)
        .then(|| Rgba::try_from(value).ok())
        .flatten()
}

/// Every named color in the current theme as #rrggbb[aa].
pub fn tokens(cx: &App) -> jeg_theme::Colors {
    jeg_theme::sources()
        .map(|(name, source)| {
            let color = resolved(name, source, cx).unwrap_or_else(|| cx.theme().colors().text);
            (name.to_owned(), to_hex(color))
        })
        .collect()
}

/// Offline mod checks run without GPUI or profile settings. Return the same
/// public snapshot a live mod sees when the bundled dark theme is selected.
pub fn theme_snapshot(cx: Option<&App>) -> jeg_theme::provider::Snapshot {
    let Some(cx) = cx else {
        return jeg_theme::provider::builtin(jeg_theme::Appearance::Dark).snapshot;
    };
    let theme = cx.theme();
    jeg_theme::provider::Snapshot {
        name: theme.name.to_string(),
        appearance: match theme.appearance() {
            ::theme::Appearance::Dark => jeg_theme::Appearance::Dark,
            ::theme::Appearance::Light => jeg_theme::Appearance::Light,
        },
        colors: tokens(cx),
    }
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

pub(super) fn overrides(colors: &BTreeMap<String, String>, opaque: bool) -> ThemeStyleContent {
    let mut style = Map::new();
    jeg_theme::set_colors(&mut style, colors, opaque);
    serde_json::from_value(Value::Object(style)).unwrap_or_default()
}

pub fn load(registry: &ThemeRegistry, path: &Path, bytes: &[u8]) -> Result<()> {
    let name = path
        .file_stem()
        .and_then(|name| name.to_str())
        .context("the theme file has no name")?;
    theme_settings::load_jeg_theme(registry, name, bytes)
}

/// Keep fallback colors for incomplete Zed themes in sync with the pinned
/// desktop renderer without adding GPUI as a dependency of the phone parser.
#[test]
fn native_color_defaults_match_the_pinned_editor() {
    use serde_json::json;
    let mut defaults = BTreeMap::new();
    for appearance in ["light", "dark"] {
        let theme = theme_settings::refine_theme(
            &serde_json::from_value(json!({
                "name": "Defaults", "appearance": appearance, "style": {}
            }))
            .unwrap(),
        );
        let mut values = BTreeMap::new();
        let extra = [
            "terminal.background",
            "terminal.foreground",
            "editor.foreground",
            "editor.gutter.background",
            "editor.line_number",
        ];
        for key in jeg_theme::sources().map(|(_, key)| key).chain(extra) {
            values.insert(key, to_hex(source_color(key, &theme).unwrap()));
        }
        values.insert("cursor", to_hex(theme.players().local().cursor));
        values.insert("error", to_hex(theme.status().error));
        defaults.insert(appearance, values);
    }
    let checked: Value = serde_json::from_str(jeg_theme::provider::NATIVE_DEFAULTS).unwrap();
    assert_eq!(json!(defaults), checked, "expected {}", json!(defaults));
}
