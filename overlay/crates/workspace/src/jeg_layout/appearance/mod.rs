//! A layout's look: theme, fonts and window chrome. The look is a layer in the
//! settings store, above `settings.json` and below live zoom, so native views
//! pick it up exactly as they do a settings change.
mod blur;
mod chrome;
mod corners;
mod fonts;
mod paint;
#[cfg(test)]
mod tests;
mod theme;

pub(super) use self::chrome::{Pressed, drag_region, pressed};
pub use self::{
    corners::Corners,
    paint::{Border, Fill, FocusLook, Padding, Paint, Shadow},
    theme::{load as load_theme, theme_snapshot, tokens},
};
pub(crate) use self::{
    corners::{Cut, Line},
    paint::{Frame, within},
};

use super::{
    options::Mods,
    schema::{Content, Kind, Node},
    state::{Composition, Layouts},
};
use ::theme::{Appearance, FontFamilyCache, SystemAppearance};
use anyhow::{Result, ensure};
use gpui::{
    App, BorrowAppContext as _, FontWeight, Global, Pixels, Point, SharedString, point, px,
};
use serde::{Deserialize, Serialize};
use settings::{
    MergeFromTrait as _, SettingsContent, SettingsStore, ThemeAppearanceMode, ThemeName,
    ThemeSelection, TitleBarVisibility, WindowBackgroundContent,
};
use std::{collections::BTreeMap, sync::Arc};

/// One theme, or one for each appearance.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ThemeChoice {
    One(String),
    Pair(ThemePair),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThemePair {
    light: String,
    dark: String,
}

impl ThemeChoice {
    fn names(&self) -> Vec<&str> {
        match self {
            Self::One(name) => vec![name],
            Self::Pair(ThemePair { light, dark }) => vec![light, dark],
        }
    }

    fn select(&self, mode: ThemeAppearanceMode) -> ThemeSelection {
        let name = |name: &str| ThemeName(name.into());
        match self {
            Self::One(theme) => ThemeSelection::Static(name(theme)),
            Self::Pair(ThemePair { light, dark }) => ThemeSelection::Dynamic {
                mode,
                light: name(light),
                dark: name(dark),
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Titlebar {
    Native,
    None,
}

/// A layout's theme, or the picker's replacement for it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct ThemePick {
    theme: Option<ThemeChoice>,
    /// Set when the person switched between light and dark on this layout.
    /// Otherwise `settings.json` decides.
    mode: Option<ThemeAppearanceMode>,
}

impl ThemePick {
    pub(super) fn authored(root: &Node) -> Self {
        Self {
            theme: root.theme.clone(),
            mode: None,
        }
    }

    fn select(&self, user: Option<&ThemeSelection>) -> Option<ThemeSelection> {
        let mode = self.mode.unwrap_or(match user {
            Some(ThemeSelection::Dynamic { mode, .. }) => *mode,
            Some(ThemeSelection::Static(_)) | None => ThemeAppearanceMode::System,
        });
        Some(self.theme.as_ref()?.select(mode))
    }
}

/// Root fields that apply to the whole app while the layout is active.
#[derive(Clone, Debug, Default, PartialEq)]
struct Look {
    pick: ThemePick,
    colors: BTreeMap<String, String>,
    font: Font,
    ui_font: Font,
    font_size: Option<f32>,
    font_weight: Option<f32>,
    font_weight_bold: Option<f32>,
    titlebar: Option<Titlebar>,
    traffic_lights: Option<[f32; 2]>,
    blur: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Font {
    family: Option<String>,
    fallbacks: Option<Vec<String>>,
}

impl Font {
    /// The first installed choice. Without one, the person's font stays.
    /// If the platform can't list its fonts, trust the layout.
    fn family(&self, installed: &[SharedString]) -> Option<&str> {
        let family = self.family.as_deref()?;
        std::iter::once(family)
            .chain(self.fallbacks.iter().flatten().map(String::as_str))
            .find(|family| installed.is_empty() || installed.iter().any(|name| name == family))
    }

    fn apply(
        &self,
        installed: &[SharedString],
        family: &mut Option<settings::FontFamilyName>,
        fallbacks: &mut Option<Vec<settings::FontFamilyName>>,
    ) {
        if let Some(name) = self.family(installed) {
            *family = Some(name.to_owned().into());
        }
        if let Some(names) = &self.fallbacks {
            *fallbacks = Some(names.iter().cloned().map(Into::into).collect());
        }
    }
}

/// Everything the settings layer depends on.
#[derive(Clone, Debug, Default, PartialEq)]
struct Applied {
    look: Look,
    installed: Vec<SharedString>,
    /// Approved mods, whose fonts the layout may name.
    mods: Mods,
    can_blur: bool,
}

impl Global for Applied {}

impl Look {
    fn of(active: &Composition, layouts: &Layouts) -> Self {
        // Layout options can replace the fonts, so read the resolved layout.
        let root = &active.layout().root;
        Self {
            pick: active.theme_pick(),
            colors: root.colors.clone(),
            font: Font {
                family: root.font.clone(),
                fallbacks: root.font_fallbacks.clone(),
            },
            ui_font: Font {
                family: root.ui_font.clone(),
                fallbacks: root.ui_font_fallbacks.clone(),
            },
            font_size: root.font_size,
            font_weight: root.font_weight,
            font_weight_bold: root.font_weight_bold,
            // Without a drag region the window couldn't be moved.
            titlebar: root.titlebar.filter(|titlebar| {
                *titlebar == Titlebar::Native || has_drag_region(root, active, &layouts.mods)
            }),
            traffic_lights: root.traffic_lights,
            blur: root.window_blur,
        }
    }

    fn fonts(&self) -> [&Font; 2] {
        [&self.font, &self.ui_font]
    }
}

impl Applied {
    /// Change the settings that are about to take effect.
    fn apply(&self, content: &mut SettingsContent) {
        let look = &self.look;
        let theme = &mut content.theme;
        if let Some(selection) = look.pick.select(theme.theme.as_ref()) {
            theme.theme = Some(selection);
        }

        let mut style = theme::overrides(&look.colors, look.blur && !self.can_blur);
        if look.blur && self.can_blur {
            style.window_background_appearance = Some(WindowBackgroundContent::Blurred);
        }
        if style != Default::default() {
            // The general overrides also reach themes previewed in the picker.
            // The person's overrides for one theme would win over those, so
            // the shown themes need the layout's colors there too.
            theme
                .experimental_theme_overrides
                .get_or_insert_default()
                .merge_from(&style);
            let names = match &theme.theme {
                Some(ThemeSelection::Static(name)) => vec![name],
                Some(ThemeSelection::Dynamic { light, dark, .. }) => vec![light, dark],
                None => Vec::new(),
            };
            for name in names {
                theme
                    .theme_overrides
                    .entry(name.0.to_string())
                    .or_default()
                    .merge_from(&style);
            }
        }

        look.font.apply(
            &self.installed,
            &mut theme.buffer_font_family,
            &mut theme.buffer_font_fallbacks,
        );
        look.ui_font.apply(
            &self.installed,
            &mut theme.ui_font_family,
            &mut theme.ui_font_fallbacks,
        );
        if let Some(size) = look.font_size {
            theme.buffer_font_size = Some(size.into());
        }
        if let Some(weight) = look.font_weight {
            theme.buffer_font_weight = Some(weight.into());
        }
        // A layout's font is its terminals' font too. Unset terminal fields
        // follow the editor font, including its live zoom.
        let terminal = content.terminal.get_or_insert_default();
        if look.font.family(&self.installed).is_some() {
            terminal.font_family = None;
            terminal.font_fallbacks = None;
        }
        if look.font_size.is_some() {
            terminal.font_size = None;
        }
        if let Some(weight) = look.font_weight {
            terminal.font_weight = Some(weight.into());
        }

        if let Some(titlebar) = look.titlebar {
            let show = &mut content.title_bar.get_or_insert_default().show;
            match titlebar {
                Titlebar::None => *show = Some(TitleBarVisibility::Never),
                Titlebar::Native if *show == Some(TitleBarVisibility::Never) => {
                    *show = Some(TitleBarVisibility::Always)
                }
                Titlebar::Native => {}
            }
        }
    }

    /// Log what the layout asks for and won't get.
    fn warn(&self, requested: &Node) {
        if requested.titlebar == Some(Titlebar::None) && self.look.titlebar.is_none() {
            log::warn!("The title bar stays, because no visible layout node sets window_drag");
        }
        if self.look.blur && !self.can_blur {
            log::warn!("This display can't blur behind the window; layout colors stay opaque");
        }
        for font in self.look.fonts() {
            if let Some(family) = &font.family
                && font.family(&self.installed) != Some(family)
            {
                log::warn!("The layout's font {family:?} is not installed");
            }
        }
    }
}

fn has_drag_region(node: &Node, active: &Composition, mods: &Mods) -> bool {
    if active.hidden(node) {
        return false;
    }
    // An optional mod block takes no space while its mod is missing. Before
    // the mods are known, assume that they will load.
    if let Some(Content::Mod(slot)) = &node.content
        && node.optional
        && mods.as_ref().is_some_and(|mods| !mods.contains(&slot.name))
    {
        return false;
    }
    let selected = active.selected(node);
    node.window_drag
        || node
            .children
            .iter()
            .filter(|child| {
                node.kind != Kind::Stack || selected.is_none_or(|selected| child.id == selected)
            })
            .any(|child| has_drag_region(child, active, mods))
}

impl Node {
    /// Check the look. Any node accepts theme and font fields, but only the
    /// root's apply.
    pub(super) fn validate_look(&self) -> Result<()> {
        let themes = self.theme.iter().flat_map(ThemeChoice::names);
        let families = [&self.font, &self.ui_font]
            .into_iter()
            .flatten()
            .chain(self.font_fallbacks.iter().flatten())
            .chain(self.ui_font_fallbacks.iter().flatten());
        for name in themes.chain(families.map(String::as_str)) {
            ensure!(
                !name.trim().is_empty() && name.len() <= 100,
                "invalid theme or font name {name:?}"
            );
        }
        theme::validate_colors(&self.colors)?;
        ensure!(
            self.font_size
                .is_none_or(|size| (6. ..=100.).contains(&size)),
            "font_size must be from 6 to 100"
        );
        for weight in [self.font_weight, self.font_weight_bold]
            .into_iter()
            .flatten()
        {
            ensure!(
                (100. ..=900.).contains(&weight),
                "font weights must be from 100 to 900"
            );
        }
        if let Some(corners) = &self.corners {
            ensure!(
                self.kind != Kind::Block,
                "only rows, columns and stacks accept corners"
            );
            corners.validate()?;
        }
        Ok(())
    }

    /// Check the fields that describe the window.
    pub(super) fn validate_window(&self, is_root: bool) -> Result<()> {
        ensure!(
            is_root
                || (self.titlebar.is_none() && self.traffic_lights.is_none() && !self.window_blur),
            "only the root accepts titlebar, traffic_lights and window_blur"
        );
        for offset in self.traffic_lights.into_iter().flatten() {
            within("traffic_lights", Some(offset), 512.)?;
        }
        Ok(())
    }
}

pub(super) fn init(cx: &mut App) {
    cx.observe_global::<Layouts>(sync).detach();
    // A person's own font settings may name local fonts too.
    fonts::load(sync, cx);
    // The observer misses layouts applied before this update ends.
    cx.defer(sync);
}

/// Bring the settings layer in line with the active layout.
fn sync(cx: &mut App) {
    if !cx.has_global::<SettingsStore>() {
        return;
    }
    let active = Layouts::active(cx);
    let layouts = cx.global::<Layouts>();
    let next = active
        .as_ref()
        .map(|active| (active, Look::of(active, layouts)))
        .filter(|(_, look)| *look != Look::default())
        .map(|(active, look)| {
            let names_font = look.fonts().into_iter().any(|font| font.family.is_some());
            let applied = Applied {
                can_blur: look.blur && blur::is_supported(cx),
                look,
                installed: if names_font {
                    FontFamilyCache::global(cx).list_font_families(cx)
                } else {
                    Vec::new()
                },
                mods: layouts.mods.clone().filter(|_| names_font),
            };
            (active, applied)
        });
    let current = cx.try_global::<Applied>();
    if current == next.as_ref().map(|(_, applied)| applied) {
        return;
    }
    let layer = match next {
        Some((active, applied)) => {
            applied.warn(&active.layout().root);
            cx.set_global(applied.clone());
            Some(
                Arc::new(move |content: &mut SettingsContent| applied.apply(content))
                    as settings::LayoutLayer,
            )
        }
        None => {
            cx.remove_global::<Applied>();
            None
        }
    };
    cx.update_global::<SettingsStore, _>(|store, cx| store.set_layout_layer(layer, cx));
    fonts::load(sync, cx);
}

fn look(cx: &App) -> Option<&Look> {
    Some(&cx.try_global::<Applied>()?.look)
}

/// The layout's override for a color that native themes don't have.
fn color_override<'a>(name: &str, cx: &'a App) -> Option<&'a str> {
    look(cx)?.colors.get(name).map(String::as_str)
}

/// The weight of bold terminal text.
pub fn bold_weight(cx: &App) -> FontWeight {
    look(cx)
        .and_then(|look| look.font_weight_bold)
        .map_or(FontWeight::BOLD, FontWeight)
}

/// Whether the layout sets the editor font size, so that a zoom saved to
/// `settings.json` would not show.
pub fn sets_font_size(cx: &App) -> bool {
    look(cx).is_some_and(|look| look.font_size.is_some())
}

/// Where macOS puts its window buttons while the layout hides the title bar.
/// `None` means that the title bar places them.
pub fn traffic_lights(cx: &App) -> Option<Point<Pixels>> {
    let look = look(cx).filter(|look| look.titlebar == Some(Titlebar::None))?;
    let [x, y] = look.traffic_lights.unwrap_or([9., 9.]);
    Some(point(px(x), px(y)))
}

/// Give a theme chosen in the picker to the active layout. Returns false if
/// the layout doesn't set a theme, so the choice belongs in `settings.json`.
pub fn pick_theme(name: &str, appearance: Appearance, cx: &mut App) -> bool {
    let system = SystemAppearance::global(cx).0;
    repick(cx, |content| {
        theme_settings::set_theme(content, name, appearance, system)
    })
}

/// Like [`pick_theme`], for switching between light and dark.
pub fn pick_mode(mode: ThemeAppearanceMode, cx: &mut App) -> bool {
    repick(cx, |content| theme_settings::set_mode(content, mode))
}

fn repick(cx: &mut App, change: impl FnOnce(&mut SettingsContent)) -> bool {
    let Some(pick) = Layouts::active(cx).map(|active| active.theme_pick()) else {
        return false;
    };
    let user = cx.global::<SettingsStore>().theme_below_layout();
    let Some(before) = pick.select(user) else {
        return false;
    };
    let mode = |selection: &ThemeSelection| match selection {
        ThemeSelection::Static(_) => None,
        ThemeSelection::Dynamic { mode, .. } => Some(*mode),
    };
    let previous = mode(&before);
    let mut content = SettingsContent::default();
    content.theme.theme = Some(before);
    change(&mut content);
    let Some(after) = content.theme.theme else {
        return false;
    };
    let chosen = ThemePick {
        mode: if mode(&after) == previous {
            pick.mode
        } else {
            mode(&after)
        },
        theme: Some(match after {
            ThemeSelection::Static(name) => ThemeChoice::One(name.0.to_string()),
            ThemeSelection::Dynamic { light, dark, .. } => ThemeChoice::Pair(ThemePair {
                light: light.0.to_string(),
                dark: dark.0.to_string(),
            }),
        }),
    };
    if let Err(error) = cx.update_global::<Layouts, _>(|layouts, _| layouts.pick_theme(chosen)) {
        log::warn!("Could not save the layout's theme: {error:#}");
    }
    true
}
