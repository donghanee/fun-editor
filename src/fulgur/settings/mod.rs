// Modified for Fun Editor. Original Fulgur license and notices apply.
pub(crate) mod file_colors;
mod persistence;
mod propagation;
mod types;
mod writer;

pub use persistence::StartupSettings;

pub use types::{
    AppSettings, DEFAULT_PROFILE_NAME, EditorSettings, InvalidServerUrl, MAX_PROFILES,
    MarkdownPreviewMode, MarkdownSettings, ProfileId, RecentFiles, ServerProfile, Settings,
    ShellSettings, SynchronizationSettings, TabColorStyle, ThemeFile, ThemeInfo, Themes,
    TitleBarStyle, new_profile_id, normalize_server_url,
};
pub use writer::SettingsWriter;

#[cfg(all(test, feature = "gpui-test-support"))]
mod tests;
