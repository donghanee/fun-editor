use super::AppSettings;
use crate::fulgur::{shared_state::SharedAppState, ui::tabs::color_tag::ColorTag};
use gpui_kit::{App, Hsla, component::Colorize};
use std::path::Path;

pub(crate) fn normalize_extension(input: &str) -> Option<String> {
    let trimmed = input.trim();
    let ext = trimmed.strip_prefix('.').unwrap_or(trimmed);
    (!ext.is_empty()
        && !ext.contains(['.', '/', '\\'])
        && !ext.contains(char::is_whitespace)
        && !ext.contains(char::is_control))
    .then(|| ext.to_lowercase())
}

fn color_key<'a>(settings: &'a AppSettings, name: &str, directory: bool) -> Option<&'a str> {
    if directory {
        return None;
    }
    let ext = Path::new(name).extension()?.to_str()?.to_lowercase();
    settings.extension_colors.get(&ext).map(String::as_str)
}

pub(crate) fn resolve_color(key: &str, cx: &App) -> Option<Hsla> {
    if key.is_ascii() && key.starts_with('#') {
        Hsla::parse_hex(key).ok()
    } else {
        ColorTag::from_key(key).map(|tag| tag.to_hsla(cx))
    }
}

pub(crate) fn file_name_color(name: &str, directory: bool, cx: &App) -> Option<Hsla> {
    let settings = &cx.try_global::<SharedAppState>()?.settings.app_settings;
    resolve_color(color_key(settings, name, directory)?, cx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_settings_and_custom_rules() {
        let mut settings: AppSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(color_key(&settings, "main.RS", false), Some("red"));
        let key = normalize_extension(" .Rs ").unwrap();
        settings.extension_colors.insert(key, "#123456".into());
        settings.extension_colors.remove("md");
        let saved = serde_json::to_string(&settings).unwrap();
        let restored = serde_json::from_str(&saved).unwrap();
        assert_eq!(color_key(&restored, "test.main.Rs", false), Some("#123456"));
        for name in ["README.md", ".rs", "no-extension", "x.", "file.unknown"] {
            assert_eq!(color_key(&restored, name, false), None);
        }
        assert_eq!(color_key(&restored, "folder.rs", true), None);
        for value in ["", ".", "a/b", "a.b", "a b"] {
            assert!(normalize_extension(value).is_none());
        }
    }
}
