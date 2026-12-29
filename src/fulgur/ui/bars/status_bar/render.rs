// Modified for Funiz Editor. Original Fulgur license and notices apply.
use super::{
    state::{StatusBar, StatusBarEvent},
    update_button::{UpdateButtonModel, is_compact_width, status_bar_update_button},
    widgets::{
        SyncButtonStyle, status_bar_button_factory, status_bar_right_item_factory,
        status_bar_sync_button, status_bar_toggle_button_factory,
    },
};
use crate::fulgur::{
    i18n::tr,
    languages::supported_languages::SupportedLanguage,
    settings::MarkdownPreviewMode,
    tab::Tab,
    ui::{
        icons::CustomIcon,
        log_view::log_toggle_available,
        tabs::editor_tab::{CsvViewMode, EditorTab},
    },
};
use gpui_kit::component::{ActiveTheme, Icon, StyledExt, h_flex, tooltip::Tooltip, v_flex};
use gpui_kit::{
    AnyElement, App, Context, Div, InteractiveElement, IntoElement, MouseButton, MouseDownEvent,
    ParentElement, Render, Role, Stateful, StatefulInteractiveElement, Styled, TestSupportExt,
    Window, div, prelude::FluentBuilder,
};

impl Render for StatusBar {
    /// Render the status bar from the owning window's current state
    ///
    /// ### Arguments
    /// - `window`: The window to render the status bar in
    /// - `cx`: The application context
    ///
    /// ### Returns
    /// - `impl IntoElement`: The rendered status bar element
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.observe_shared_state(cx);
        let update_button = UpdateButtonModel::from_shared_state(cx).map(|model| {
            status_bar_update_button(model, is_compact_width(window.viewport_size().width), cx)
        });
        let Some(fulgur_entity) = self.fulgur.upgrade() else {
            return div().into_any_element();
        };
        let fulgur = fulgur_entity.read(cx);
        let active_tab = fulgur.active_tab(cx);
        // Tabs without a text buffer get the bar only to announce an update.
        if !matches!(active_tab, Some(Tab::Editor(_) | Tab::Shell(_))) {
            return render_update_only_bar(update_button, cx);
        }
        let active_editor_tab = active_tab.and_then(Tab::as_editor);
        let labels = StatusBar::compute_labels(active_tab, cx);
        // A shell has no language, encoding or cursor line to report.
        let shell_label = match active_tab {
            Some(Tab::Shell(shell)) => Some(shell.view.read(cx).status_label()),
            _ => None,
        };
        let is_shell = shell_label.is_some();

        let jump_to_line_button = status_bar_button_factory(
            "status-jump-to-line",
            labels.line_col,
            cx.theme().border,
            cx.theme().muted,
        )
        .aria_label("Jump to line")
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|_, _event: &MouseDownEvent, _window, cx| {
                cx.emit(StatusBarEvent::JumpToLine);
            }),
        );
        let language_button = status_bar_button_factory(
            "status-language",
            labels.language_label,
            cx.theme().border,
            cx.theme().muted,
        )
        .aria_label("Select language")
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|_, _event: &MouseDownEvent, _window, cx| {
                cx.emit(StatusBarEvent::SelectLanguage);
            }),
        );
        let (preview_button, toolbar_button) = match active_editor_tab {
            None => (
                div().id("status-preview").test_support(),
                div().id("status-toolbar").test_support(),
            ),
            Some(active_editor_tab) => {
                let editor_id = active_editor_tab.id;
                let preview_active = match fulgur
                    .settings
                    .editor_settings
                    .markdown_settings
                    .preview_mode
                {
                    MarkdownPreviewMode::DedicatedTab => fulgur.tabs.iter().any(|t| {
                        matches!(t.read(cx), Tab::MarkdownPreview(p) if p.source_tab_id == editor_id)
                    }),
                    MarkdownPreviewMode::Panel => active_editor_tab.show_markdown_preview,
                };
                let preview_button = status_bar_toggle_button_factory(
                    "status-preview",
                    "Preview".to_string(),
                    cx.theme().border,
                    cx.theme().muted,
                    preview_active,
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|_, _event: &MouseDownEvent, _window, cx| {
                        cx.emit(StatusBarEvent::ToggleMarkdownPreview);
                    }),
                );
                let toolbar_button = status_bar_toggle_button_factory(
                    "status-toolbar",
                    "Toolbar".to_string(),
                    cx.theme().border,
                    cx.theme().muted,
                    active_editor_tab.show_markdown_toolbar,
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|_, _event: &MouseDownEvent, _window, cx| {
                        cx.emit(StatusBarEvent::ToggleMarkdownToolbar);
                    }),
                );
                (preview_button, toolbar_button)
            }
        };
        let is_large_file = active_editor_tab.is_some_and(|tab| tab.large_file);
        let current_language =
            active_editor_tab.map_or(SupportedLanguage::Plain, |tab| tab.language);
        let is_csv = current_language == SupportedLanguage::Csv;
        let csv_table_active =
            active_editor_tab.is_some_and(|tab| tab.csv_view_mode == CsvViewMode::Table);
        let csv_view_button = status_bar_toggle_button_factory(
            "status-csv-view",
            "Table".to_string(),
            cx.theme().border,
            cx.theme().muted,
            csv_table_active,
        )
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|_, _event: &MouseDownEvent, _window, cx| {
                cx.emit(StatusBarEvent::ToggleCsvView);
            }),
        );
        let log_path = active_editor_tab.and_then(|tab| tab.file_path().cloned());
        let log_toggle_visible = log_path.as_deref().is_some_and(log_toggle_available);
        let is_read_only = active_editor_tab.is_some_and(|tab| tab.read_only);
        let log_view_active = active_editor_tab.is_some_and(|tab| tab.log_view);
        let log_follow_active = active_editor_tab.is_some_and(|tab| tab.log_follow);
        let log_button = status_bar_toggle_button_factory(
            "status-log-view",
            "Log".to_string(),
            cx.theme().border,
            cx.theme().muted,
            log_view_active,
        )
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|_, _event: &MouseDownEvent, _window, cx| {
                cx.emit(StatusBarEvent::ToggleLogView);
            }),
        );
        let log_follow_button = status_bar_toggle_button_factory(
            "status-log-follow",
            "Follow".to_string(),
            cx.theme().border,
            cx.theme().muted,
            log_follow_active,
        )
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|_, _event: &MouseDownEvent, _window, cx| {
                cx.emit(StatusBarEvent::ToggleLogFollow);
            }),
        );
        let is_markdown = matches!(
            current_language,
            SupportedLanguage::Markdown | SupportedLanguage::MarkdownInline
        );
        let profiles = &fulgur
            .settings
            .app_settings
            .synchronization_settings
            .profiles;
        let (sync_button_state, show_spinner) = StatusBar::sync_button_state(profiles, cx);
        let profile_statuses = StatusBar::sync_profiles_tooltip_data(profiles, cx);
        let sync_button = status_bar_sync_button(
            SyncButtonStyle {
                connected_icon: Icon::new(CustomIcon::Zap),
                disconnected_icon: Icon::new(CustomIcon::ZapOff),
                border_color: cx.theme().border,
                connected_color: cx.theme().primary,
                connected_foreground_color: cx.theme().primary_foreground,
                connected_hover_color: cx.theme().primary_hover,
                disconnected_color: cx.theme().danger,
                disconnected_foreground_color: cx.theme().danger_foreground,
                disconnected_hover_color: cx.theme().danger_hover,
                connecting_color: cx.theme().warning,
                connecting_foreground_color: cx.theme().warning_foreground,
            },
            sync_button_state,
            show_spinner,
        )
        .id("sync-status-button")
        .role(Role::Button)
        .aria_label(sync_button_state.accessibility_label())
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|_, _event, _window, cx| {
                cx.emit(StatusBarEvent::OpenShareSheet);
            }),
        )
        .when(!profile_statuses.is_empty(), move |this| {
            this.tooltip(move |window, cx| {
                let rows = profile_statuses.clone();
                Tooltip::element(move |_, cx| {
                    let mut container = v_flex().gap_1().py_1().px_1();
                    for (name, label) in &rows {
                        container = container.child(
                            h_flex()
                                .gap_2()
                                .child(div().text_sm().font_semibold().child(format!("{name}:")))
                                .child(
                                    div()
                                        .text_sm()
                                        .text_color(cx.theme().muted_foreground)
                                        .child(label.clone()),
                                ),
                        );
                    }
                    container
                })
                .build(window, cx)
            })
        });
        let blocks_user_edits = active_editor_tab.is_some_and(EditorTab::blocks_user_edits);
        let line_ending_item = labels.line_ending.map(|line_ending| {
            if blocks_user_edits {
                return status_bar_right_item_factory(
                    line_ending.label().to_string(),
                    cx.theme().border,
                )
                .into_any_element();
            }
            let target = line_ending.toggled().label();
            let convert_label = crate::fulgur::i18n::format(
                format_args!("Convert line endings to {target}"),
                format_args!("줄 끝을 {target}(으)로 변환"),
            );
            status_bar_button_factory(
                "status-line-ending",
                line_ending.label(),
                cx.theme().border,
                cx.theme().muted,
            )
            .aria_label(convert_label.clone())
            .tooltip(move |window, cx| Tooltip::new(convert_label.clone()).build(window, cx))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _event: &MouseDownEvent, _window, cx| {
                    cx.emit(StatusBarEvent::ToggleLineEnding);
                }),
            )
            .into_any_element()
        });
        let color_picker_active = fulgur.color_picker_bar.read(cx).is_visible();
        let color_button = status_bar_toggle_button_factory(
            "status-color-picker",
            "Color".to_string(),
            cx.theme().border,
            cx.theme().muted,
            color_picker_active,
        )
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|_, _event: &MouseDownEvent, _window, cx| {
                cx.emit(StatusBarEvent::ToggleColorPicker);
            }),
        );
        let soft_wrap_visible = fulgur.can_toggle_soft_wrap(cx);
        let soft_wrap_button = status_bar_toggle_button_factory(
            "status-soft-wrap",
            tr("Wrap", "줄바꿈"),
            cx.theme().border,
            cx.theme().muted,
            fulgur.settings.editor_settings.soft_wrap,
        )
        .debug_selector(|| "status-soft-wrap".into())
        .aria_label(tr("Toggle word wrap", "자동 줄바꿈 전환"))
        .tooltip(|window, cx| Tooltip::new(soft_wrap_tooltip()).build(window, cx))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|_, _event: &MouseDownEvent, _window, cx| {
                cx.emit(StatusBarEvent::ToggleSoftWrap);
            }),
        );
        status_bar_container(cx)
            .child(
                div()
                    .flex()
                    .justify_start()
                    .when(
                        fulgur
                            .settings
                            .app_settings
                            .synchronization_settings
                            .is_synchronization_activated,
                        |this| this.child(sync_button),
                    )
                    // App-wide notices come first so narrow windows clip document controls instead.
                    .children(update_button)
                    .when(!is_large_file && !is_shell, |this| {
                        this.child(language_button)
                    })
                    .when(is_markdown && !is_large_file, |this| {
                        this.child(preview_button)
                    })
                    .when(is_markdown && !is_read_only, |this| {
                        this.child(toolbar_button)
                    })
                    .when(is_csv && !is_large_file, |this| this.child(csv_view_button))
                    .when(log_toggle_visible, |this| this.child(log_button))
                    .when(log_view_active, |this| this.child(log_follow_button)),
            )
            .child(
                div()
                    .flex()
                    .justify_end()
                    .when_some(labels.not_loaded_label, |this, label| {
                        this.child(status_bar_right_item_factory(label, cx.theme().border))
                    })
                    .when(is_read_only, |this| {
                        this.child(status_bar_right_item_factory(
                            "Read-only".to_string(),
                            cx.theme().border,
                        ))
                    })
                    .when(soft_wrap_visible, |this| this.child(soft_wrap_button))
                    .when_some(shell_label, |this, label| {
                        this.child(
                            div()
                                .debug_selector(|| "status-shell".into())
                                .child(status_bar_right_item_factory(label, cx.theme().border)),
                        )
                    })
                    .when(!is_shell, |this| {
                        this.child(color_button)
                            .child(jump_to_line_button)
                            .child(
                                status_bar_button_factory(
                                    "status-encoding",
                                    labels.encoding_label,
                                    cx.theme().border,
                                    cx.theme().muted,
                                )
                                .aria_label(tr("File encoding", "파일 인코딩"))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|_, _, _, cx| {
                                        cx.emit(StatusBarEvent::SelectEncoding);
                                    }),
                                ),
                            )
                            .children(line_ending_item)
                    }),
            )
            .into_any_element()
    }
}

/// The bar background, border and text color shared by every status bar layout
///
/// ### Arguments
/// - `cx`: The application context
///
/// ### Returns
/// - `Div`: An empty status bar row
fn status_bar_container(cx: &App) -> Div {
    h_flex()
        // Keep focus where it was: without this, the focusable window root claims every click
        .on_any_mouse_down(|_event, window, _cx| window.prevent_default())
        .justify_between()
        .bg(cx.theme().tab_bar)
        .py_0()
        .my_0()
        .border_t_1()
        .border_color(cx.theme().border)
        .text_color(cx.theme().foreground)
}

/// Render the bar of a tab without editing controls, which only announces an update
///
/// ### Arguments
/// - `update_button`: The update button, when an update is available
/// - `cx`: The application context
///
/// ### Returns
/// - `AnyElement`: The bar with only the update button, or nothing without an update
fn render_update_only_bar(update_button: Option<Stateful<Div>>, cx: &App) -> AnyElement {
    match update_button {
        Some(update_button) => status_bar_container(cx)
            .child(div().flex().justify_start().child(update_button))
            .into_any_element(),
        None => div().into_any_element(),
    }
}

/// Tooltip for the soft wrap toggle, naming the platform shortcut
///
/// ### Returns
/// - `&'static str`: The localized tooltip text
fn soft_wrap_tooltip() -> &'static str {
    if cfg!(target_os = "macos") {
        tr("Word wrap (⌥Z)", "자동 줄바꿈 (⌥Z)")
    } else {
        tr("Word wrap (Alt+Z)", "자동 줄바꿈 (Alt+Z)")
    }
}
