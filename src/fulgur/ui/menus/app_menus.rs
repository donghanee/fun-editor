// Modified for Funiz Editor. Original Fulgur license and notices apply.
use super::actions::{
    About, ClearRecentFiles, CloseAllFiles, CloseFile, CloseWindow, FindInFile, GetTheme,
    JumpToLine, NewFile, NewShell, NewWindow, NextTab, NoneAction, OpenFile, OpenPath,
    OpenRecentFile, OpenRemote, PreviousTab, PrintFile, Quit, SaveFile, SaveFileAs, SelectTheme,
    SettingsTab, ToggleColorPicker, ToggleCommandPalette, ToggleSoftWrap, ViewLog,
};
use crate::fulgur::Fulgur;
use crate::fulgur::shared_state::SharedAppState;
use gpui_kit::base::input::{AddCursorAbove, AddCursorBelow};
#[cfg(not(target_os = "macos"))]
use gpui_kit::component::GlobalState;
use gpui_kit::{App, Menu, MenuItem};
use std::path::PathBuf;

/// Build the menus for the Fulgur instance
///
/// ### Arguments
/// - `recent_files`: The list of recent files to display, most recent first
///
/// ### Returns
/// - `Vec<Menu>`: The menus for the Fulgur instance
pub fn build_menus(recent_files: &[PathBuf]) -> Vec<Menu> {
    let recent_files_items = if recent_files.is_empty() {
        vec![MenuItem::action(
            crate::fulgur::i18n::text("No recent files"),
            NoneAction,
        )]
    } else {
        let mut items: Vec<MenuItem> = recent_files
            .iter()
            .map(|file| MenuItem::action(file.display().to_string(), OpenRecentFile(file.clone())))
            .collect();
        items.push(MenuItem::Separator);
        items.push(MenuItem::action(
            crate::fulgur::i18n::text("Clear recent files"),
            ClearRecentFiles,
        ));
        items
    };
    vec![
        Menu {
            name: "Fun Editor".into(),
            disabled: false,
            items: vec![
                MenuItem::action(crate::fulgur::i18n::text("About Fun Editor"), About),
                MenuItem::Separator,
                MenuItem::action(crate::fulgur::i18n::text("Settings"), SettingsTab),
                MenuItem::action(crate::fulgur::i18n::text("Select theme"), SelectTheme),
                MenuItem::action(crate::fulgur::i18n::text("Get more themes..."), GetTheme),
                MenuItem::Separator,
                MenuItem::action(crate::fulgur::i18n::text("Quit"), Quit),
            ],
        },
        Menu {
            name: crate::fulgur::i18n::text("File").into(),
            disabled: false,
            items: vec![
                MenuItem::action(crate::fulgur::i18n::text("New"), NewFile),
                MenuItem::action(crate::fulgur::i18n::text("New Shell"), NewShell),
                MenuItem::action(crate::fulgur::i18n::text("New Window"), NewWindow),
                MenuItem::action(crate::fulgur::i18n::text("Open..."), OpenFile),
                MenuItem::action(
                    crate::fulgur::i18n::text("Add Folder..."),
                    super::AddWorkspaceFolder,
                ),
                MenuItem::action(crate::fulgur::i18n::text("Quick Open..."), super::QuickOpen),
                MenuItem::action(crate::fulgur::i18n::text("Open from path..."), OpenPath),
                MenuItem::action(crate::fulgur::i18n::text("Open remote file..."), OpenRemote),
                MenuItem::Submenu(Menu {
                    name: crate::fulgur::i18n::text("Recent Files").into(),
                    disabled: false,
                    items: recent_files_items,
                }),
                MenuItem::separator(),
                MenuItem::action(crate::fulgur::i18n::text("Save"), SaveFile),
                MenuItem::action(crate::fulgur::i18n::text("Save as..."), SaveFileAs),
                MenuItem::separator(),
                MenuItem::action(crate::fulgur::i18n::text("Print..."), PrintFile),
                MenuItem::separator(),
                MenuItem::action(crate::fulgur::i18n::text("Close file"), CloseFile),
                MenuItem::action(crate::fulgur::i18n::text("Close all files"), CloseAllFiles),
                MenuItem::action(crate::fulgur::i18n::text("Close Window"), CloseWindow),
            ],
        },
        Menu {
            name: crate::fulgur::i18n::text("Edit").into(),
            disabled: false,
            items: vec![
                MenuItem::action(
                    crate::fulgur::i18n::text("Undo"),
                    gpui_kit::component::input::Undo,
                ),
                MenuItem::action(
                    crate::fulgur::i18n::text("Redo"),
                    gpui_kit::component::input::Redo,
                ),
                MenuItem::separator(),
                MenuItem::action(
                    crate::fulgur::i18n::text("Cut"),
                    gpui_kit::component::input::Cut,
                ),
                MenuItem::action(
                    crate::fulgur::i18n::text("Copy"),
                    gpui_kit::component::input::Copy,
                ),
                MenuItem::action(
                    crate::fulgur::i18n::text("Paste"),
                    gpui_kit::component::input::Paste,
                ),
                MenuItem::separator(),
                MenuItem::action(
                    crate::fulgur::i18n::text("Add Cursor Above"),
                    AddCursorAbove,
                ),
                MenuItem::action(
                    crate::fulgur::i18n::text("Add Cursor Below"),
                    AddCursorBelow,
                ),
                MenuItem::separator(),
                MenuItem::action(crate::fulgur::i18n::text("Find & Replace"), FindInFile),
            ],
        },
        Menu {
            name: crate::fulgur::i18n::text("View").into(),
            disabled: false,
            items: vec![
                MenuItem::action(crate::fulgur::i18n::text("Explorer"), super::ToggleExplorer),
                MenuItem::action(
                    crate::fulgur::i18n::text("Command palette"),
                    ToggleCommandPalette,
                ),
                MenuItem::action(crate::fulgur::i18n::text("Color picker"), ToggleColorPicker),
                MenuItem::action(crate::fulgur::i18n::text("Soft Wrap"), ToggleSoftWrap),
                MenuItem::separator(),
                MenuItem::action(crate::fulgur::i18n::text("View log"), ViewLog),
                // macOS appends "Enter Full Screen" to the View menu, other platforms add nothing
                #[cfg(target_os = "macos")]
                MenuItem::separator(),
            ],
        },
        Menu {
            name: crate::fulgur::i18n::text("Go").into(),
            disabled: false,
            items: vec![
                MenuItem::action(crate::fulgur::i18n::text("Next Tab"), NextTab),
                MenuItem::action(crate::fulgur::i18n::text("Previous Tab"), PreviousTab),
                MenuItem::Separator,
                MenuItem::action(crate::fulgur::i18n::text("Jump to line"), JumpToLine),
            ],
        },
    ]
}

/// Inputs of the application menus, compared between rebuilds
#[derive(PartialEq, Eq)]
struct AppMenuInputs {
    /// Recent file paths, most recent first
    recent_files: Vec<PathBuf>,
}

impl AppMenuInputs {
    /// Read the menu inputs from the shared application state.
    ///
    /// ### Arguments
    /// - `cx`: The application context
    ///
    /// ### Returns
    /// - `AppMenuInputs`: The current recent files
    fn current(cx: &App) -> Self {
        Self {
            recent_files: cx.global::<SharedAppState>().settings.get_recent_files(),
        }
    }
}

impl Fulgur {
    /// Register the app-scope observer that rebuilds the application menus when their inputs change.
    ///
    /// ### Arguments
    /// - `cx`: The application context
    pub fn register_app_menus_observer(cx: &mut App) {
        let mut last_inputs = AppMenuInputs::current(cx);
        cx.observe_global::<SharedAppState>(move |cx| {
            let inputs = AppMenuInputs::current(cx);
            if last_inputs == inputs {
                return;
            }
            rebuild_app_menus(&inputs, cx);
            last_inputs = inputs;
        })
        .detach();
    }
}

/// Rebuild the application menus, and reload every window's `AppMenuBar` on non-macOS platforms.
///
/// ### Arguments
/// - `inputs`: The recent files to show
/// - `cx`: The application context
fn rebuild_app_menus(inputs: &AppMenuInputs, cx: &mut App) {
    cx.set_menus(build_menus(&inputs.recent_files));
    #[cfg(not(target_os = "macos"))]
    {
        if let Some(owned_menus) = cx.get_menus() {
            GlobalState::global_mut(cx).set_app_menus(owned_menus);
        }
        let windows = cx
            .global::<crate::fulgur::window_manager::WindowManager>()
            .get_all_windows();
        for fulgur in windows.into_iter().filter_map(|weak| weak.upgrade()) {
            fulgur.update(cx, |this: &mut Fulgur, cx| {
                this.title_bar.update(
                    cx,
                    crate::fulgur::ui::bars::titlebar::CustomTitleBar::reload_app_menu_bar,
                );
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::build_menus;
    use crate::fulgur::ui::menus::{CheckForUpdates, CloseWindow, NewFile, NewShell, ViewLog};
    use core::prelude::v1::test;
    use gpui_kit::base::input::{AddCursorAbove, AddCursorBelow};
    use gpui_kit::{Action, MenuItem};

    fn menu_exposes(menu_name: &str, action: &dyn Action) -> bool {
        build_menus(&[])
            .iter()
            .filter(|menu| menu.name == menu_name)
            .flat_map(|menu| menu.items.iter())
            .any(|item| match item {
                MenuItem::Action { action: bound, .. } => bound.partial_eq(action),
                _ => false,
            })
    }

    #[test]
    fn test_edit_menu_exposes_multi_cursor_actions() {
        assert!(menu_exposes("Edit", &AddCursorAbove));
        assert!(menu_exposes("Edit", &AddCursorBelow));
    }

    #[test]
    fn test_view_menu_exposes_view_log() {
        assert!(menu_exposes("View", &ViewLog));
    }

    #[test]
    fn test_view_menu_ends_with_a_separator_only_on_macos() {
        let menus = build_menus(&[]);
        let view_menu = menus
            .iter()
            .find(|menu| menu.name == "View")
            .expect("View menu should exist");
        let ends_with_separator = matches!(view_menu.items.last(), Some(MenuItem::Separator));
        assert_eq!(ends_with_separator, cfg!(target_os = "macos"));
    }

    #[test]
    fn test_file_menu_offers_new_shell_right_after_new() {
        let menus = build_menus(&[]);
        let file_menu = menus
            .iter()
            .find(|menu| menu.name == "File")
            .expect("File menu should exist");
        let new_index = file_menu.items.iter().position(
            |item| matches!(item, MenuItem::Action { action, .. } if action.partial_eq(&NewFile)),
        );
        let shell_index = file_menu.items.iter().position(
            |item| matches!(item, MenuItem::Action { action, .. } if action.partial_eq(&NewShell)),
        );
        assert_eq!(shell_index, new_index.map(|index| index + 1));
        assert!(!menu_exposes("Fun Editor", &NewShell));
    }

    #[test]
    fn test_close_window_lives_in_the_file_menu_only() {
        assert!(menu_exposes("File", &CloseWindow));
        assert!(!menu_exposes("Fun Editor", &CloseWindow));
    }

    #[test]
    fn test_app_menu_omits_check_for_updates() {
        assert!(!menu_exposes("Fun Editor", &CheckForUpdates));
    }
}
