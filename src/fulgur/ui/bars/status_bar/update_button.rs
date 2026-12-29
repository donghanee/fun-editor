//! Status bar button announcing a newer release, shown only while an update is available.
use super::state::StatusBar;
use crate::fulgur::{
    i18n::text,
    shared_state::SharedAppState,
    ui::menus::open_available_update,
    utils::updater::{UpdateChannel, UpdateInfo},
};
use gpui_kit::component::{ActiveTheme, StyledExt, tooltip::Tooltip, v_flex};
use gpui_kit::{
    App, ClickEvent, Context, Div, InteractiveElement, ParentElement, Pixels, Role, Stateful,
    StatefulInteractiveElement, Styled, div, px,
};

/// Element id and debug selector of the update button
pub(super) const UPDATE_BUTTON_ID: &str = "status-update";

/// Window width below which the button drops the "Update" word and shows only the version
const COMPACT_WIDTH: Pixels = px(720.);

/// What the update button shows for one available release
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct UpdateButtonModel {
    /// Version with a single `v` prefix, as in `v1.4.0`
    version: String,
    /// Where the click sends the user, localized
    action: &'static str,
}

impl UpdateButtonModel {
    /// Describe the button for a release
    ///
    /// ### Arguments
    /// - `latest_version`: The newer version, with or without a leading `v`
    /// - `channel`: The store or site the running build was installed from
    ///
    /// ### Returns
    /// - `UpdateButtonModel`: The version label and the localized action
    pub(super) fn new(latest_version: &str, channel: UpdateChannel) -> Self {
        let version = latest_version.trim().trim_start_matches(['v', 'V']);
        Self {
            version: format!("v{version}"),
            action: update_action_text(channel),
        }
    }

    /// Read the available update from the shared state
    ///
    /// ### Arguments
    /// - `cx`: The application context
    ///
    /// ### Returns
    /// - `Some(UpdateButtonModel)`: When an update is available
    /// - `None`: Otherwise, so the button stays hidden
    pub(super) fn from_shared_state(cx: &App) -> Option<Self> {
        cx.global::<SharedAppState>()
            .available_update
            .as_ref()
            .map(Self::from_update)
    }

    /// Describe the button for an update found by the update check
    ///
    /// ### Arguments
    /// - `update`: The available update
    ///
    /// ### Returns
    /// - `UpdateButtonModel`: The version label and the localized action
    fn from_update(update: &UpdateInfo) -> Self {
        Self::new(&update.latest_version, update.channel)
    }

    /// The text inside the button
    ///
    /// ### Arguments
    /// - `compact`: Whether the window is too narrow for the "Update" word
    ///
    /// ### Returns
    /// - `String`: `Update v1.4.0`, or `v1.4.0` when compact
    pub(super) fn label(&self, compact: bool) -> String {
        if compact {
            self.version.clone()
        } else {
            format!("{} {}", text("Update"), self.version)
        }
    }

    /// The name a screen reader announces for the button
    ///
    /// ### Returns
    /// - `String`: The version followed by where the click leads
    pub(super) fn accessibility_label(&self) -> String {
        format!("{} {}, {}", text("Update"), self.version, self.action)
    }
}

/// Describe where an update is installed from
///
/// ### Arguments
/// - `channel`: The store or site the running build was installed from
///
/// ### Returns
/// - `&'static str`: The localized action shown in the tooltip
pub(super) fn update_action_text(channel: UpdateChannel) -> &'static str {
    match channel {
        UpdateChannel::GitHub => text("Download from GitHub"),
        UpdateChannel::MacAppStore => text("Update in the App Store"),
        UpdateChannel::MicrosoftStore => text("Update in the Microsoft Store"),
    }
}

/// Whether a window is too narrow for the full update label
///
/// ### Arguments
/// - `window_width`: The width of the window drawing the status bar
///
/// ### Returns
/// - `bool`: `true` when only the version should be shown
pub(super) fn is_compact_width(window_width: Pixels) -> bool {
    window_width < COMPACT_WIDTH
}

/// Build the update button of the status bar
///
/// ### Arguments
/// - `model`: What the button shows
/// - `compact`: Whether the window is too narrow for the "Update" word
/// - `cx`: The status bar context
///
/// ### Returns
/// - `Stateful<Div>`: The clickable update button
pub(super) fn status_bar_update_button(
    model: UpdateButtonModel,
    compact: bool,
    cx: &Context<StatusBar>,
) -> Stateful<Div> {
    let theme = cx.theme();
    let (background, foreground, hover) =
        (theme.success, theme.success_foreground, theme.success_hover);
    let label = model.label(compact);
    let accessibility_label = model.accessibility_label();
    let UpdateButtonModel { version, action } = model;
    div()
        .id(UPDATE_BUTTON_ID)
        .debug_selector(|| UPDATE_BUTTON_ID.into())
        .role(Role::Button)
        .aria_label(accessibility_label)
        .flex()
        .flex_shrink_0()
        .items_center()
        .whitespace_nowrap()
        .text_xs()
        .font_semibold()
        .px_3()
        .py_1()
        .bg(background)
        .text_color(foreground)
        .hover(move |this| this.bg(hover))
        .cursor_pointer()
        .child(label)
        .tooltip(move |window, cx| {
            let version = version.clone();
            Tooltip::element(move |_, cx| {
                v_flex()
                    .gap_1()
                    .py_1()
                    .px_1()
                    .child(div().text_sm().font_semibold().child(format!(
                        "{} {version}",
                        text("A new version of Fun Editor is available:")
                    )))
                    .child(
                        div()
                            .text_sm()
                            .text_color(cx.theme().muted_foreground)
                            .child(action),
                    )
            })
            .build(window, cx)
        })
        .on_click(cx.listener(|_, _event: &ClickEvent, window, cx| {
            cx.stop_propagation();
            open_available_update(window, cx);
        }))
}

#[cfg(test)]
mod tests {
    use super::{UpdateButtonModel, is_compact_width, update_action_text};
    use crate::fulgur::{i18n::text, utils::updater::UpdateChannel};
    use gpui_kit::px;

    const CHANNELS: [UpdateChannel; 3] = [
        UpdateChannel::GitHub,
        UpdateChannel::MacAppStore,
        UpdateChannel::MicrosoftStore,
    ];

    #[test]
    fn label_shows_the_version_once_prefixed() {
        for version in ["1.4.0", "v1.4.0", " V1.4.0 "] {
            let model = UpdateButtonModel::new(version, UpdateChannel::GitHub);
            assert_eq!(model.label(true), "v1.4.0");
            assert_eq!(model.label(false), format!("{} v1.4.0", text("Update")));
        }
    }

    #[test]
    fn every_channel_names_a_distinct_install_source() {
        let actions = CHANNELS.map(update_action_text);
        assert!(actions.iter().all(|action| !action.is_empty()));
        assert_ne!(actions[0], actions[1]);
        assert_ne!(actions[1], actions[2]);
        assert_ne!(actions[0], actions[2]);
        for (channel, action) in CHANNELS.into_iter().zip(actions) {
            let label = UpdateButtonModel::new("2.0.0", channel).accessibility_label();
            assert!(label.contains("v2.0.0"), "{label}");
            assert!(label.ends_with(action), "{label}");
        }
    }

    #[test]
    fn narrow_windows_use_the_compact_label() {
        assert!(is_compact_width(px(480.)));
        assert!(is_compact_width(px(719.)));
        assert!(!is_compact_width(px(720.)));
        assert!(!is_compact_width(px(1280.)));
    }
}

#[cfg(all(test, feature = "gpui-test-support"))]
mod window_tests {
    use super::UPDATE_BUTTON_ID;
    use crate::fulgur::{
        shared_state::SharedAppState,
        utils::updater::{UpdateChannel, UpdateInfo},
    };
    use crate::test_support::{open_rendered_window, setup_test_globals};
    use gpui_kit::{BorrowAppContext, TestAppContext, VisualTestContext};

    /// Replace the available update in the shared state
    ///
    /// ### Arguments
    /// - `cx`: The test application context
    /// - `update`: The update to announce, or `None` to clear it
    fn set_available_update(cx: &mut TestAppContext, update: Option<UpdateInfo>) {
        cx.update(|cx| {
            cx.update_global::<SharedAppState, _>(|shared, _| shared.available_update = update);
        });
    }

    /// Whether each window currently draws the update button
    ///
    /// ### Arguments
    /// - `windows`: The visual contexts of the open windows
    ///
    /// ### Returns
    /// - `Vec<bool>`: One entry per window, in order
    fn update_button_shown(windows: &mut [&mut VisualTestContext]) -> Vec<bool> {
        windows
            .iter_mut()
            .map(|window| {
                window.run_until_parked();
                window.debug_bounds(UPDATE_BUTTON_ID).is_some()
            })
            .collect()
    }

    #[gpui_kit::test]
    fn update_button_follows_the_shared_state_in_every_window(cx: &mut TestAppContext) {
        setup_test_globals(cx);
        let (_, _, mut first) = open_rendered_window(cx);
        let (_, _, mut second) = open_rendered_window(cx);
        assert_eq!(
            update_button_shown(&mut [&mut first, &mut second]),
            [false, false]
        );

        set_available_update(
            cx,
            Some(UpdateInfo {
                latest_version: "99.0.0".to_string(),
                channel: UpdateChannel::GitHub,
            }),
        );
        assert_eq!(
            update_button_shown(&mut [&mut first, &mut second]),
            [true, true]
        );

        set_available_update(cx, None);
        assert_eq!(
            update_button_shown(&mut [&mut first, &mut second]),
            [false, false]
        );
    }
}
