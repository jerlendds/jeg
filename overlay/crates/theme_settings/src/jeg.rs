//! Register a portable theme before resolving the user's selected theme.
use anyhow::{Context as _, Result};
use theme::ThemeRegistry;

/// Load a compact Jeg palette or a native Zed theme family. Finish parsing
/// before updating the registry so a broken edit leaves the last theme live.
pub fn load_jeg_theme(registry: &ThemeRegistry, name: &str, bytes: &[u8]) -> Result<()> {
    let value: serde_json::Value = serde_json_lenient::from_slice(bytes)?;
    if value.get("themes").is_some() {
        return super::load_user_theme(registry, bytes);
    }
    let expanded = jeg_theme::expand(name, value).with_context(|| format!("theme {name}"))?;
    let content = serde_json::from_value(serde_json::to_value(&expanded)?)?;
    let mut theme = super::refine_theme(&content);
    theme.jeg_colors = expanded.extra;
    registry.insert_themes([theme]);
    Ok(())
}
