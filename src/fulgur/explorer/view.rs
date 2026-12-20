// Modified for Fun Editor. Original Fulgur license and notices apply.
use super::{
    Fulgur, Location,
    dialogs::Action,
    icons::entry_icon,
    model::{ExplorerPane, TreeRoot, TreeRow},
    tr,
};
use crate::fulgur::settings::file_colors::file_name_color;
use crate::fulgur::ui::icons::CustomIcon;
use gpui_kit::assets::IconName;
use gpui_kit::base::{Tab, Tabs};
use gpui_kit::component::{
    ActiveTheme, Disableable, Icon, Selectable, Sizable, StyledExt,
    button::{Button, ButtonVariants},
    h_flex,
    menu::{ContextMenuExt, PopupMenuItem},
    scroll::ScrollableElement,
    tooltip::Tooltip,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    AnyElement, AssetSource as _, Context, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Role, StatefulInteractiveElement, Styled, WeakEntity, Window, div, px,
    uniform_list,
};
use std::collections::HashSet;
use std::rc::Rc;

// The application serves icons only from its own `assets/` folder, so the
// hidden-files glyphs are compiled in from GPUI Kit's bundled Lucide catalog.
gpui_kit::assets::icon_assets!(HiddenIconAsset, [Eye, EyeOff]);

/// Lucide glyph for the hidden-files toggle: an open eye while hidden files show.
fn hidden_files_icon(shown: bool) -> Icon {
    let path = if shown {
        IconName::Eye
    } else {
        IconName::EyeOff
    }
    .path();
    match HiddenIconAsset.load(&path) {
        Ok(Some(svg)) => Icon::default().data(&svg),
        _ => Icon::default().path(path),
    }
}

/// Hover hint of the hidden-files toggle, naming what a click does next.
fn hidden_files_tooltip(shown: bool) -> &'static str {
    if shown {
        tr("Hide hidden files", "숨김 파일 숨기기")
    } else {
        tr("Show hidden files", "숨김 파일 표시")
    }
}

/// Why a saved connection cannot open a shell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ShellBlock {
    Profile,
    Session,
}

impl ShellBlock {
    fn reason(self) -> &'static str {
        match self {
            Self::Profile => tr(
                "Shell is unavailable on a read-only connection. Add a writable connection to use it.",
                "읽기 전용 연결에서는 셸을 사용할 수 없습니다. 쓰기 가능한 연결을 추가하세요.",
            ),
            Self::Session => tr(
                "Shell is unavailable in a read-only session.",
                "읽기 전용 세션에서는 셸을 사용할 수 없습니다.",
            ),
        }
    }
}

/// Saved-connection row action that opens an interactive shell tab.
fn render_shell_button(
    i: usize,
    profile: String,
    blocked: Option<ShellBlock>,
    view: &WeakEntity<Fulgur>,
) -> AnyElement {
    let owner = view.clone();
    let description = blocked.map_or(tr("Open SSH shell", "SSH 셸 열기"), ShellBlock::reason);
    let button = Button::new(("open-ssh-shell", i))
        .debug_selector(move || {
            if blocked.is_some() {
                format!("open-ssh-shell-{i}-disabled")
            } else {
                format!("open-ssh-shell-{i}")
            }
        })
        .ghost()
        .xsmall()
        .icon(CustomIcon::Terminal)
        .label(tr("Shell", "셸"))
        .disabled(blocked.is_some())
        .tooltip(description)
        .accessibility_label(tr("Open SSH shell", "SSH 셸 열기"))
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            let _ = owner.update(cx, |this, cx| this.request_ssh_shell(&profile, window, cx));
        });
    // A disabled button has no click handler, so keep its click off the row.
    div()
        .id(("open-ssh-shell-slot", i))
        .flex_shrink_0()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(button)
        .into_any_element()
}

/// Saved-connection root action that moves the connection up one folder.
fn render_ssh_parent_button(i: usize, location: Location, view: &WeakEntity<Fulgur>) -> AnyElement {
    let owner = view.clone();
    let name = tr("Go to parent folder", "상위 폴더로 이동");
    let description = match &location {
        Location::Ssh { path, .. } => format!("{name} ({path})"),
        Location::Local(_) => name.to_owned(),
    };
    let button = Button::new(("ssh-parent", i))
        .debug_selector(move || format!("ssh-parent-{i}"))
        .ghost()
        .xsmall()
        .icon(Icon::default().path("icons/corner-left-up.svg"))
        .tooltip(description)
        .accessibility_label(name)
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            let _ = owner.update(cx, |this, cx| {
                this.explorer.tree_rows = None;
                this.go_to_ssh_parent(location.clone(), window, cx);
            });
        });
    // Keep presses on the arrow from selecting, collapsing or previewing the row.
    div()
        .id(("ssh-parent-slot", i))
        .flex_shrink_0()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(button)
        .into_any_element()
}

#[cfg(all(test, feature = "gpui-test-support"))]
thread_local! {
    /// Profiles whose Shell button was clicked, recorded instead of connecting.
    static SHELL_REQUESTS: std::cell::RefCell<Option<Vec<String>>> =
        const { std::cell::RefCell::new(None) };
}

impl Fulgur {
    fn request_ssh_shell(&mut self, profile: &str, window: &mut Window, cx: &mut Context<Self>) {
        #[cfg(all(test, feature = "gpui-test-support"))]
        if SHELL_REQUESTS
            .with_borrow_mut(|log| log.as_mut().map(|log| log.push(profile.into())))
            .is_some()
        {
            return;
        }
        self.open_ssh_shell(profile, window, cx);
    }
}

impl Fulgur {
    /// SSH toolbar action that opens the local `~/.ssh/config` in an editor tab.
    fn render_ssh_config_button(cx: &Context<Self>) -> Button {
        let description = tr(
            "Open ~/.ssh/config, creating it if missing in a writable session.",
            "~/.ssh/config 파일을 엽니다. 쓰기 가능한 세션에서는 없으면 만듭니다.",
        );
        Button::new("open-ssh-config")
            .debug_selector(|| "open-ssh-config".into())
            .small()
            .ghost()
            .icon(CustomIcon::FileCode)
            .tooltip(description)
            .accessibility_label(tr("Open ~/.ssh/config", "~/.ssh/config 열기"))
            .on_click(cx.listener(|this, _, window, cx| this.open_ssh_config(window, cx)))
    }

    pub(in crate::fulgur) fn render_explorer(&mut self, cx: &Context<Self>) -> AnyElement {
        let pane = self.explorer.pane;
        let rows = if let Some(rows) = &self.explorer.tree_rows {
            Rc::clone(rows)
        } else {
            let rows = Rc::new(self.explorer.pane_entries());
            // Git has no rows; keep the last tree selection for its folder fallback.
            if pane.is_tree()
                && let Some(selected) = &self.explorer.selected
                && !rows.iter().any(|row| row.same_item(selected))
            {
                self.explorer.selected = rows
                    .iter()
                    .find(|row| row.entry.location == selected.entry.location)
                    .cloned();
            }
            self.explorer.tree_rows = Some(Rc::clone(&rows));
            rows
        };
        let focus = self
            .explorer
            .focus
            .get_or_insert_with(|| cx.focus_handle())
            .clone();
        let keyboard_rows = Rc::clone(&rows);
        let header = h_flex()
            .px_2()
            .h_8()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_sm()
                    .font_semibold()
                    .child(tr("Explorer", "탐색기")),
            )
            .child(
                Button::new("workspace-search")
                    .ghost()
                    .small()
                    .label(tr("Find", "찾기"))
                    .on_click(cx.listener(|this, _, window, cx| this.quick_open(window, cx))),
            );
        let body = if pane.is_tree() {
            self.render_tree_pane(rows, cx)
        } else {
            self.render_git_pane(cx)
        };
        v_flex()
            .id("workspace-panel")
            .debug_selector(|| "workspace-panel".into())
            .track_focus(&focus)
            .on_key_down(
                cx.listener(move |this, event: &gpui_kit::KeyDownEvent, w, cx| {
                    if keyboard_rows.is_empty() || !this.explorer.pane.is_tree() {
                        return;
                    }
                    let selected = this
                        .explorer
                        .selected
                        .as_ref()
                        .and_then(|sel| keyboard_rows.iter().position(|r| r.same_item(sel)));
                    let index = match event.keystroke.key.as_str() {
                        "down" => selected.map_or(0, |i| (i + 1).min(keyboard_rows.len() - 1)),
                        "up" => selected.unwrap_or(0).saturating_sub(1),
                        "enter" | "right" | "left" => {
                            let Some(index) = selected else { return };
                            let entry = &keyboard_rows[index].entry;
                            if event.keystroke.key == "enter"
                                || (entry.directory
                                    && ((event.keystroke.key == "left")
                                        == this.explorer.expanded.contains(&entry.location)))
                            {
                                this.activate_entry(entry, w, cx);
                            }
                            cx.stop_propagation();
                            return;
                        }
                        _ => return,
                    };
                    this.explorer.supersede_file_open();
                    this.explorer.selected = Some(keyboard_rows[index].clone());
                    this.explorer
                        .tree_scroll()
                        .scroll_to_item(index, gpui_kit::ScrollStrategy::Nearest);
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .size_full()
            .min_w(px(160.))
            .overflow_hidden()
            .bg(cx.theme().sidebar)
            .child(header)
            .child(Self::render_explorer_tabs(pane, cx))
            .child(body)
            .into_any_element()
    }

    fn render_explorer_tabs(current: ExplorerPane, cx: &Context<Self>) -> AnyElement {
        let theme = cx.theme();
        let (selected_fg, muted, accent, border) = (
            theme.foreground,
            theme.muted_foreground,
            theme.primary,
            theme.border,
        );
        let count = ExplorerPane::ALL.len();
        Tabs::new("explorer-tabs")
            .aria_label(tr("Explorer views", "탐색기 보기"))
            .flex()
            .w_full()
            .px_1()
            .border_b_1()
            .border_color(border)
            .children(ExplorerPane::ALL.into_iter().enumerate().map(|(i, pane)| {
                let selected = pane == current;
                let name = format!("{pane:?}").to_lowercase();
                Tab::new(("explorer-tab", i))
                    .debug_selector(move || {
                        format!(
                            "explorer-tab-{name}{}",
                            if selected { "-selected" } else { "" }
                        )
                    })
                    .selected(selected)
                    .set_position(i + 1, count)
                    .accessibility_label(pane.label())
                    .flex_1()
                    .min_w_0()
                    .h_7()
                    .text_sm()
                    .cursor_pointer()
                    .text_color(muted)
                    .border_b_2()
                    .border_color(gpui_kit::transparent_black())
                    .styles(|s| {
                        s.selected(|s| {
                            s.text_color(selected_fg)
                                .border_color(accent)
                                .font_semibold()
                        })
                    })
                    .child(div().truncate().child(pane.label()))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.explorer.set_pane(pane);
                        cx.notify();
                    }))
            }))
            .into_any_element()
    }

    fn render_tree_pane(&self, rows: Rc<Vec<TreeRow>>, cx: &Context<Self>) -> AnyElement {
        let pane = self.explorer.pane;
        let view = cx.entity().downgrade();
        let selected = self.explorer.selected.clone();
        let active = self
            .get_active_editor_tab(cx)
            .and_then(|tab| match &tab.location {
                crate::fulgur::editor_tab::TabLocation::Local(p) => {
                    Some(Location::Local(p.clone()))
                }
                crate::fulgur::editor_tab::TabLocation::Remote(s) => Some(Location::Ssh {
                    profile: s.profile_id.clone()?,
                    path: s.path.clone(),
                }),
                _ => None,
            });
        let expanded = self.explorer.expanded.clone();
        let pending = self.explorer.pending.clone();
        let errors = self.explorer.errors.clone();
        let hover = cx.theme().secondary;
        let read_only_session = Self::shared_state(cx).read_only_session;
        let read_only_profiles: HashSet<String> = self
            .explorer
            .profiles
            .values()
            .filter(|profile| profile.read_only)
            .map(|profile| profile.id.clone())
            .collect();
        // SSH-09: a shell can change the server, so read-only access never opens one.
        let shell_blocked = move |profile: &str| {
            if read_only_session {
                Some(ShellBlock::Session)
            } else if read_only_profiles.contains(profile) {
                Some(ShellBlock::Profile)
            } else {
                None
            }
        };
        // Saved-connection roots that can move up one folder.
        let parent_roots: HashSet<Location> = self
            .explorer
            .roots
            .iter()
            .filter(|root| {
                matches!(root, Location::Ssh { .. }) && self.explorer.can_go_to_ssh_parent(root)
            })
            .cloned()
            .collect();
        let add = if pane == ExplorerPane::Ssh {
            Button::new("add-ssh")
                .debug_selector(|| "explorer-add-ssh".into())
                .small()
                .ghost()
                .label("+ SSH")
                .on_click(cx.listener(|_, _, w, c| Self::new_profile(w, c)))
        } else {
            Button::new("add-folder")
                .debug_selector(|| "explorer-add-folder".into())
                .small()
                .ghost()
                .label(tr("+ Folder", "+ 폴더"))
                .on_click(cx.listener(|this, _, w, c| this.add_workspace_folder(w, c)))
        };
        // Wrap so every control stays reachable at the minimum sidebar width.
        let toolbar = h_flex()
            .flex_wrap()
            .gap_1()
            .px_1()
            .items_center()
            .child(add)
            .child(
                Button::new("hidden-files")
                    .debug_selector(|| "explorer-hidden-files".into())
                    .small()
                    .ghost()
                    .icon(hidden_files_icon(self.explorer.hidden))
                    .tooltip(hidden_files_tooltip(self.explorer.hidden))
                    .accessibility_label(tr("Hidden", "숨김"))
                    .selected(self.explorer.hidden)
                    .toggled(self.explorer.hidden)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.explorer.hidden = !this.explorer.hidden;
                        this.explorer.tree_rows = None;
                        cx.notify();
                    })),
            )
            .when(pane == ExplorerPane::Ssh, |toolbar| {
                toolbar.child(Self::render_ssh_config_button(cx))
            });
        let empty = rows.is_empty().then(|| {
            div()
                .debug_selector(|| "workspace-empty".into())
                .p_2()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(if pane == ExplorerPane::Ssh {
                    tr(
                        "Add an SSH connection to browse it.",
                        "SSH 연결을 추가해 탐색하세요.",
                    )
                } else {
                    tr("Add a folder to browse it.", "폴더를 추가해 탐색하세요.")
                })
        });
        let list = uniform_list("workspace-tree", rows.len(), move |range, _, cx| {
            range
                .map(|i| {
                    let tree_row = &rows[i];
                    let e = &tree_row.entry;
                    let key = &e.location;
                    let is_expanded = e.directory && expanded.contains(key);
                    let (icon_path, kind) = if tree_row.ssh_connection {
                        ("icons/ssh-connection.svg", tr("SSH connection", "SSH 연결"))
                    } else {
                        entry_icon(&e.name, e.directory, is_expanded)
                    };
                    let color = file_name_color(&e.name, e.directory, cx);
                    let indicator = if pending.contains_key(key) {
                        Some(("icons/loader-circle.svg", tr("Loading", "불러오는 중")))
                    } else if errors.contains_key(key) {
                        Some((
                            "icons/triangle-alert.svg",
                            tr("Failed to load", "불러오기 실패"),
                        ))
                    } else if e.directory {
                        Some((
                            if is_expanded {
                                "icons/chevron-down.svg"
                            } else {
                                "icons/chevron-right.svg"
                            },
                            kind,
                        ))
                    } else {
                        None
                    };
                    // Favorite copies of a root get neither control: they would act on the
                    // connection while the favorite stays where it is.
                    let workspace_root = tree_row.ssh_connection
                        && matches!(tree_row.root.as_ref(), TreeRoot::Workspace(_));
                    let root_path = match key {
                        Location::Ssh { path, .. } if workspace_root => {
                            Some(gpui_kit::SharedString::from(path.clone()))
                        }
                        _ => None,
                    };
                    let select = view.clone();
                    let activate = tree_row.clone();
                    let menu_view = view.clone();
                    let menu_row = tree_row.clone();
                    let mut row = h_flex()
                        .id(("workspace-row", i))
                        .role(Role::TreeItem)
                        .aria_label(e.name.clone())
                        .debug_selector(move || format!("workspace-row-{i}"))
                        .h(px(25.))
                        .w_full()
                        .pl(px(9.
                            + f32::from(u16::try_from(tree_row.depth).unwrap_or(256))
                                * 12.))
                        .text_sm()
                        .items_center()
                        .cursor_pointer()
                        .hover(move |s| s.bg(hover))
                        .gap(px(4.))
                        .when(e.directory, |row| row.aria_expanded(is_expanded))
                        .child(
                            div()
                                .id(("workspace-disclosure", i))
                                .w(px(10.))
                                .flex_shrink_0()
                                .when_some(indicator, |slot, (path, title)| {
                                    slot.child(Icon::default().path(path).size(px(10.)))
                                        .tooltip(move |window, cx| {
                                            Tooltip::new(title).build(window, cx)
                                        })
                                }),
                        )
                        .child(
                            div()
                                .id(("workspace-icon", i))
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .debug_selector(move || format!("workspace-icon-{i}-{icon_path}"))
                                .text_color(color.unwrap_or(cx.theme().muted_foreground))
                                .child(Icon::default().path(icon_path).size(px(16.)))
                                .tooltip(move |window, cx| Tooltip::new(kind).build(window, cx)),
                        )
                        .child(
                            div()
                                .id(("workspace-label", i))
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .when_some(color, Styled::text_color)
                                .child(e.name.clone())
                                // The current remote folder stays discoverable even at `/`,
                                // where the Up control is hidden.
                                .when_some(root_path, |label, path| {
                                    label
                                        .debug_selector(move || format!("ssh-root-path-{i}"))
                                        .tooltip(move |window, cx| {
                                            Tooltip::new(path.clone()).build(window, cx)
                                        })
                                }),
                        );
                    if workspace_root && let Location::Ssh { profile, .. } = key {
                        // Keep the actions clear of the overlaid scrollbar track.
                        row = row.pr(px(16.));
                        if is_expanded && parent_roots.contains(key) {
                            row = row.child(render_ssh_parent_button(i, key.clone(), &view));
                        }
                        let blocked = shell_blocked(profile);
                        row = row.child(render_shell_button(i, profile.clone(), blocked, &view));
                    }
                    if selected.as_ref().is_some_and(|r| r.same_item(tree_row))
                        || active.as_ref() == Some(key)
                    {
                        row = row.bg(hover);
                    }
                    row.on_click(move |event, w, cx| {
                        let _ = select.update(cx, |this, cx| {
                            if let Some(focus) = &this.explorer.focus {
                                w.focus(focus, cx);
                            }
                            this.explorer.selected = Some(activate.clone());
                            match event.click_count() {
                                0 | 1 => this.open_entry(
                                    &activate.entry,
                                    super::OpenMode::Preview,
                                    w,
                                    cx,
                                ),
                                2 if !activate.entry.directory => {
                                    this.activate_entry(&activate.entry, w, cx);
                                }
                                _ => {}
                            }
                            cx.notify();
                        });
                    })
                    .context_menu(move |mut menu, _, cx| {
                        let Some(owner) = menu_view.upgrade() else {
                            return menu;
                        };
                        let explorer = &owner.read(cx).explorer;
                        let item = &menu_row.entry;
                        let mut actions = explorer.entry_actions(item);
                        // The favorite's own name sits next to its toggle.
                        let at = actions
                            .iter()
                            .position(|(action, _)| *action == Action::Favorite)
                            .map_or(actions.len(), |i| i + 1);
                        actions.splice(at..at, explorer.favorite_folder_actions(&menu_row));
                        if workspace_root {
                            // Group connection actions just before the delete entry.
                            let at = actions
                                .iter()
                                .position(|(action, _)| *action == Action::Remove)
                                .unwrap_or(actions.len());
                            actions.splice(at..at, explorer.ssh_root_actions(item));
                        }
                        for (action, title) in actions {
                            let disabled = action == Action::DeleteRemoteFolder
                                && explorer.writable_folder_profile(item).is_none();
                            let view = menu_view.clone();
                            let entry = item.clone();
                            menu =
                                menu.item(PopupMenuItem::new(title).disabled(disabled).on_click(
                                    move |_, w, cx| {
                                        let _ = view.update(cx, |this, cx| {
                                            this.entry_action(action, entry.clone(), w, cx);
                                        });
                                    },
                                ));
                        }
                        menu
                    })
                })
                .collect()
        })
        .track_scroll(self.explorer.tree_scroll())
        .flex_1()
        .min_h_0();
        let notice = self
            .explorer
            .selected
            .as_ref()
            .and_then(|r| self.explorer.errors.get(&r.entry.location));
        v_flex()
            .id("workspace-tree-pane")
            .role(Role::TabPanel)
            .aria_label(pane.label())
            .flex_1()
            .min_h_0()
            .child(toolbar)
            .children(empty)
            .child(
                v_flex()
                    .id("workspace-tree-container")
                    .role(Role::Tree)
                    .aria_label(tr("Explorer", "탐색기"))
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(list)
                    .vertical_scrollbar(self.explorer.tree_scroll()),
            )
            .children(notice.map(|e| div().p_2().text_xs().child(e.clone())))
            .into_any_element()
    }
}

#[cfg(all(test, feature = "gpui-test-support"))]
mod tests {
    use crate::fulgur::{
        Fulgur,
        explorer::model::Profile,
        git::{GitChange, GitKind, GitSnapshot},
    };
    use crate::test_support::setup_fulgur_with_root;
    use gpui_kit::component::{WindowExt, input::InputState};
    use gpui_kit::{
        AppContext, BorrowAppContext, Modifiers, MouseButton, TestAppContext, VisualTestContext,
    };

    fn draw(view: &mut VisualTestContext) {
        view.run_until_parked();
        view.update(|window, cx| window.draw(cx).clear(cx));
    }

    fn click(view: &mut VisualTestContext, selector: &'static str) {
        let point = view.debug_bounds(selector).expect(selector).center();
        view.simulate_click(point, Modifiers::none());
        draw(view);
    }

    fn shown(view: &mut VisualTestContext, selector: &'static str) -> bool {
        view.debug_bounds(selector).is_some()
    }

    fn change(path: &str, kind: GitKind, present: bool) -> GitChange {
        GitChange {
            path: path.into(),
            original: None,
            kind,
            present,
        }
    }

    #[gpui_kit::test]
    fn tree_scrollbar_drags_to_the_last_file_in_each_pane(cx: &mut TestAppContext) {
        use super::Location;
        use crate::fulgur::explorer::model::Entry;
        use gpui_kit::base::ScrollbarHandle;
        use gpui_kit::component::{Theme, scroll::ScrollbarMode};
        use gpui_kit::{point, px};

        let (app, mut view) = setup_fulgur_with_root(cx);
        view.update(|_, cx| {
            Theme::set_scrollbar_mode(ScrollbarMode::Always, cx);
            app.update(cx, |this, cx| {
                // Populate both trees without accessing a filesystem or connecting to SSH.
                for i in 0..128 {
                    let name = format!("{i}.txt");
                    for location in [
                        Location::Local(name.clone().into()),
                        Location::Ssh {
                            profile: "fixture".into(),
                            path: format!("/{name}"),
                        },
                    ] {
                        let file = Entry {
                            location,
                            name: name.clone(),
                            directory: false,
                        };
                        this.explorer.favorites.push(file.into());
                    }
                }
                this.explorer.collapsed = false;
                this.explorer.tree_rows = None;
                cx.notify();
            });
        });
        draw(&mut view);

        let drag_to_end = |view: &mut VisualTestContext| {
            assert!(shown(view, "workspace-row-0"));
            assert!(!shown(view, "workspace-row-127"));
            let bounds = view.update(|_, cx| app.read(cx).explorer.tree_scroll().viewport_bounds());
            let thumb = point(bounds.right() - px(8.), bounds.top() + px(8.));
            let end = point(thumb.x, bounds.bottom() - px(8.));
            view.simulate_mouse_move(thumb, None, Modifiers::none());
            view.simulate_mouse_down(thumb, MouseButton::Left, Modifiers::none());
            view.simulate_mouse_move(end, MouseButton::Left, Modifiers::none());
            view.simulate_mouse_up(end, MouseButton::Left, Modifiers::none());
            draw(view);
            assert!(shown(view, "workspace-row-127"));
            assert!(!shown(view, "workspace-row-0"));
        };
        drag_to_end(&mut view);
        click(&mut view, "explorer-tab-ssh");
        drag_to_end(&mut view);
    }

    #[gpui_kit::test]
    fn tabs_separate_trees_and_git_gates_commit(cx: &mut TestAppContext) {
        let fixture = tempfile::tempdir().unwrap();
        std::fs::create_dir(fixture.path().join("docs")).unwrap();
        let (app, mut view) = setup_fulgur_with_root(cx);
        view.update(|window, cx| {
            app.update(cx, |this, cx| {
                this.add_local_root(fixture.path().to_owned(), window, cx);
                let profile =
                    Profile::new("fixture".into(), "ssh://tester@fixture/srv", false).unwrap();
                this.install_profile(profile).unwrap();
            });
        });
        draw(&mut view);
        assert!(shown(&mut view, "explorer-tab-files-selected"));
        assert!(shown(&mut view, "workspace-icon-0-icons/folder-open.svg"));
        assert!(shown(&mut view, "workspace-icon-1-icons/folder.svg"));
        assert!(!shown(&mut view, "workspace-row-2"));

        click(&mut view, "explorer-tab-ssh");
        assert!(shown(&mut view, "explorer-tab-ssh-selected"));
        assert!(shown(
            &mut view,
            "workspace-icon-0-icons/ssh-connection.svg"
        ));
        assert!(!shown(&mut view, "workspace-row-1"));

        click(&mut view, "explorer-tab-git");
        assert!(shown(&mut view, "explorer-tab-git-selected"));
        assert!(!shown(&mut view, "workspace-row-0"));
        assert!(shown(&mut view, "git-empty-none"));

        view.update(|window, cx| {
            app.update(cx, |this, cx| {
                this.explorer.git.message = Some(cx.new(|cx| InputState::new(window, cx)));
                this.explorer.git.snapshot = Some(GitSnapshot {
                    root: "/tmp/repo".into(),
                    branch: "main".into(),
                    upstream: Some("origin/main".into()),
                    ahead: 2,
                    behind: 1,
                    changes: vec![
                        change("src/a.rs", GitKind::Modified, true),
                        change("gone.txt", GitKind::Deleted, false),
                    ]
                    .into(),
                    ..Default::default()
                });
                cx.notify();
            });
        });
        draw(&mut view);
        for selector in [
            "git-branch",
            "git-upstream-+2-1",
            "git-change-0-M",
            "git-change-1-D",
            "git-diff-0",
            "git-diff-1",
            "git-open-0",
            "git-commit-all-blocked",
        ] {
            assert!(shown(&mut view, selector), "{selector}");
        }
        assert!(
            !shown(&mut view, "git-open-1"),
            "deleted files cannot be opened"
        );

        let set = |view: &mut VisualTestContext,
                   f: &dyn Fn(
            &mut Fulgur,
            &mut gpui_kit::Window,
            &mut gpui_kit::Context<Fulgur>,
        )| {
            view.update(|window, cx| {
                app.update(cx, |this, cx| {
                    f(this, window, cx);
                    cx.notify();
                });
            });
            draw(view);
        };
        set(&mut view, &|this, window, cx| {
            let message = this.explorer.git.message.clone().unwrap();
            message.update(cx, |m, cx| m.set_value("Fix", window, cx));
        });
        assert!(shown(&mut view, "git-commit-all-ready"));

        // Progress keeps the repository visible but blocks commits.
        set(&mut view, &|this, _, _| this.explorer.git.busy = true);
        assert!(shown(&mut view, "git-progress"));
        assert!(shown(&mut view, "git-branch"));
        assert!(shown(&mut view, "git-commit-all-blocked"));

        set(&mut view, &|this, _, _| {
            this.explorer.git.busy = false;
            let snapshot = this.explorer.git.snapshot.as_mut().unwrap();
            let conflict = change("both.rs", GitKind::Conflict, true);
            snapshot.changes = snapshot.changes.iter().cloned().chain([conflict]).collect();
        });
        assert!(shown(&mut view, "git-change-2-U"));
        assert!(shown(&mut view, "git-commit-all-blocked"));
        assert!(shown(&mut view, "git-commit-hint"));

        set(&mut view, &|this, _, _| {
            this.explorer.git.snapshot.as_mut().unwrap().changes = Vec::new().into();
            this.explorer.git.read_only = true;
        });
        assert!(shown(&mut view, "git-clean"));
        assert!(shown(&mut view, "git-commit-all-blocked"));

        click(&mut view, "explorer-tab-files");
        assert!(shown(&mut view, "workspace-icon-0-icons/folder-open.svg"));
        assert!(!shown(&mut view, "git-pane"));
    }

    #[gpui_kit::test]
    fn git_diff_opens_a_read_only_dialog(cx: &mut TestAppContext) {
        let (app, mut view) = setup_fulgur_with_root(cx);
        let tabs = view.update(|_, cx| app.read(cx).tabs.len());
        view.update(|window, cx| {
            app.update(cx, |_, cx| {
                Fulgur::show_git_diff(
                    std::path::Path::new("src/a.rs"),
                    "@@ -1,2 +1,2 @@\n-old\n+\tnew\n same\n",
                    window,
                    cx,
                );
            });
        });
        draw(&mut view);
        view.update(|window, cx| assert!(window.has_active_dialog(cx)));
        for selector in [
            "git-diff",
            "git-diff-line-0-hunk",
            "git-diff-line-1-removed",
            "git-diff-line-2-added",
            "git-diff-line-3-context",
        ] {
            assert!(shown(&mut view, selector), "{selector}");
        }
        assert_eq!(view.update(|_, cx| app.read(cx).tabs.len()), tabs);
        view.simulate_keystrokes("escape");
        draw(&mut view);
        view.update(|window, cx| assert!(!window.has_active_dialog(cx)));
    }

    fn git(dir: &std::path::Path, args: &[&str]) -> String {
        let out = std::process::Command::new("git")
            .current_dir(dir)
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    }

    /// Right-click the Git row for `path` in the current snapshot.
    fn open_git_row_menu(view: &mut VisualTestContext, app: &gpui_kit::Entity<Fulgur>, path: &str) {
        draw(view);
        let (i, kind) = view.update(|_, cx| {
            let snapshot = app
                .read(cx)
                .explorer
                .git
                .snapshot
                .clone()
                .expect("snapshot");
            let i = snapshot
                .changes
                .iter()
                .position(|c| c.path == std::path::Path::new(path))
                .unwrap_or_else(|| panic!("{path} in {:?}", snapshot.changes));
            (i, snapshot.changes[i].kind)
        });
        let code = match kind {
            GitKind::Modified => "M",
            GitKind::Untracked => "?",
            GitKind::Deleted => "D",
            other => panic!("unexpected {other:?}"),
        };
        let selector: &'static str = Box::leak(format!("git-change-{i}-{code}").into_boxed_str());
        let point = view.debug_bounds(selector).expect(selector).center();
        view.simulate_mouse_down(point, MouseButton::Right, Modifiers::none());
        view.simulate_mouse_up(point, MouseButton::Right, Modifiers::none());
        draw(view);
    }

    fn clipboard(view: &mut VisualTestContext) -> Option<String> {
        view.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text()))
    }

    #[gpui_kit::test]
    fn git_row_context_menu_copies_ignores_and_confirms_untracking(cx: &mut TestAppContext) {
        let fixture = tempfile::tempdir().unwrap();
        let repo = fixture.path().canonicalize().unwrap();
        git(&repo, &["init", "--quiet"]);
        for (key, value) in [
            ("user.name", "Fixture"),
            ("user.email", "fixture@example.invalid"),
            ("commit.gpgSign", "false"),
            ("core.hooksPath", "/dev/null"),
        ] {
            git(&repo, &["config", key, value]);
        }
        std::fs::write(repo.join("tracked.txt"), "one\n").unwrap();
        git(&repo, &["add", "tracked.txt"]);
        git(&repo, &["commit", "--quiet", "-m", "init"]);
        std::fs::write(repo.join("tracked.txt"), "two\n").unwrap();
        std::fs::write(repo.join("new.txt"), "new\n").unwrap();
        let ignore_file = repo.join(".gitignore");

        let (app, mut view) = setup_fulgur_with_root(cx);
        view.update(|window, cx| {
            app.update(cx, |this, cx| this.add_local_root(repo.clone(), window, cx));
        });
        draw(&mut view);
        click(&mut view, "explorer-tab-git");
        draw(&mut view);

        // Menu order for a present, tracked file:
        // Show Changes, Open File, Copy Repository-Relative Path, Stop Tracking and Ignore….
        open_git_row_menu(&mut view, &app, "tracked.txt");
        view.simulate_keystrokes("down enter");
        draw(&mut view);
        assert!(shown(&mut view, "git-diff"), "Show Changes opens the diff");
        view.simulate_keystrokes("escape");
        draw(&mut view);
        view.update(|window, cx| assert!(!window.has_active_dialog(cx)));

        open_git_row_menu(&mut view, &app, "tracked.txt");
        view.simulate_keystrokes("up up enter");
        draw(&mut view);
        assert_eq!(clipboard(&mut view).as_deref(), Some("tracked.txt"));

        // Escape on the confirmation performs no writes.
        open_git_row_menu(&mut view, &app, "tracked.txt");
        view.simulate_keystrokes("up enter");
        draw(&mut view);
        assert!(shown(&mut view, "git-untrack-path"));
        view.simulate_keystrokes("escape");
        draw(&mut view);
        view.update(|window, cx| {
            assert!(!window.has_active_dialog(cx));
            assert!(!app.read(cx).explorer.git.busy);
        });
        assert!(!ignore_file.exists());
        assert_eq!(git(&repo, &["ls-files", "tracked.txt"]), "tracked.txt\n");

        // Read-only repositories keep ignore disabled, so the last enabled entry is Copy.
        view.update(|_, cx| app.update(cx, |this, _| this.explorer.git.read_only = true));
        open_git_row_menu(&mut view, &app, "new.txt");
        view.simulate_keystrokes("up enter");
        draw(&mut view);
        assert_eq!(clipboard(&mut view).as_deref(), Some("new.txt"));
        assert!(!ignore_file.exists());
        view.update(|_, cx| app.update(cx, |this, _| this.explorer.git.read_only = false));

        // Untracked files are ignored directly.
        open_git_row_menu(&mut view, &app, "new.txt");
        view.simulate_keystrokes("up enter");
        draw(&mut view);
        draw(&mut view);
        let rules = std::fs::read_to_string(&ignore_file).unwrap();
        assert!(rules.lines().any(|l| l == "/new.txt"), "{rules:?}");
        assert!(repo.join("new.txt").exists());

        // Confirming keeps the working file and stages its removal.
        open_git_row_menu(&mut view, &app, "tracked.txt");
        view.simulate_keystrokes("up enter");
        draw(&mut view);
        assert!(shown(&mut view, "git-untrack-path"));
        view.simulate_keystrokes("enter");
        draw(&mut view);
        draw(&mut view);
        view.update(|window, cx| assert!(!window.has_active_dialog(cx)));
        let rules = std::fs::read_to_string(&ignore_file).unwrap();
        assert!(rules.lines().any(|l| l == "/tracked.txt"), "{rules:?}");
        assert_eq!(
            std::fs::read_to_string(repo.join("tracked.txt")).unwrap(),
            "two\n"
        );
        assert_eq!(git(&repo, &["ls-files", "tracked.txt"]), "");
        assert_eq!(
            git(&repo, &["diff", "--cached", "--name-status"]),
            "D\ttracked.txt\n"
        );
    }

    #[gpui_kit::test]
    fn deleted_git_rows_copy_their_path_without_open_or_ignore(cx: &mut TestAppContext) {
        let (app, mut view) = setup_fulgur_with_root(cx);
        click(&mut view, "explorer-tab-git");
        view.update(|window, cx| {
            app.update(cx, |this, cx| {
                this.explorer.git.message = Some(cx.new(|cx| InputState::new(window, cx)));
                this.explorer.git.snapshot = Some(GitSnapshot {
                    root: "/tmp/repo".into(),
                    branch: "main".into(),
                    changes: vec![change("dir/gone.txt", GitKind::Deleted, false)].into(),
                    ..Default::default()
                });
                cx.notify();
            });
        });
        // Show Changes and Copy are the only entries; the last one is Copy.
        open_git_row_menu(&mut view, &app, "dir/gone.txt");
        view.simulate_keystrokes("up enter");
        draw(&mut view);
        assert_eq!(clipboard(&mut view).as_deref(), Some("dir/gone.txt"));
        view.update(|window, cx| assert!(!window.has_active_dialog(cx)));
    }

    fn toggle_favorite(view: &mut VisualTestContext, row: &'static str) {
        let point = view.debug_bounds(row).unwrap().center();
        view.simulate_mouse_down(point, MouseButton::Right, Modifiers::none());
        view.simulate_mouse_up(point, MouseButton::Right, Modifiers::none());
        draw(view);
        view.simulate_keystrokes("down down enter");
        draw(view);
    }

    #[gpui_kit::test]
    fn favorite_subfolder_shows_its_own_children(cx: &mut TestAppContext) {
        let fixture = tempfile::tempdir().unwrap();
        let nested = fixture.path().join("docs").join("manual");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::write(nested.join("sample.py"), "").unwrap();
        std::fs::write(nested.join(".hidden"), "").unwrap();
        let (app, mut view) = setup_fulgur_with_root(cx);
        view.update(|window, cx| {
            app.update(cx, |this, cx| {
                this.add_local_root(fixture.path().to_owned(), window, cx);
            });
        });
        draw(&mut view);
        toggle_favorite(&mut view, "workspace-row-1");
        let favorite = view.debug_bounds("workspace-row-0").unwrap().center();
        view.simulate_click(favorite, Modifiers::none());
        draw(&mut view);
        assert!(
            view.debug_bounds("workspace-icon-1-icons/folder.svg")
                .is_some()
        );
        view.simulate_keystrokes("down right");
        draw(&mut view);
        assert!(
            view.debug_bounds("workspace-icon-2-icons/file-types/python.svg")
                .is_some()
        );
        assert!(
            view.debug_bounds("workspace-icon-6-icons/file-types/python.svg")
                .is_some()
        );

        // Keyboard navigation must stay in the workspace copy after clicking it.
        let manual = view.debug_bounds("workspace-row-5").unwrap().center();
        view.simulate_click(manual, Modifiers::none());
        draw(&mut view);
        view.simulate_keystrokes("down right");
        draw(&mut view);
        assert!(
            view.debug_bounds("workspace-icon-6-icons/file-types/python.svg")
                .is_some()
        );

        toggle_favorite(&mut view, "workspace-row-0");
        assert!(
            view.debug_bounds("workspace-icon-3-icons/file-types/python.svg")
                .is_some()
        );
        assert!(view.debug_bounds("workspace-row-4").is_none());
        toggle_favorite(&mut view, "workspace-row-1");
        assert!(
            view.debug_bounds("workspace-icon-2-icons/file-types/python.svg")
                .is_some()
        );

        view.simulate_click(favorite, Modifiers::none());
        draw(&mut view);
        toggle_favorite(&mut view, "workspace-row-0");
        view.simulate_keystrokes("right");
        draw(&mut view);
        assert!(
            view.debug_bounds("workspace-icon-2-icons/folder.svg")
                .is_some()
        );
    }

    #[gpui_kit::test]
    fn folder_icon_tracks_clicks_and_children_show_their_file_type(cx: &mut TestAppContext) {
        let fixture = tempfile::tempdir().unwrap();
        std::fs::write(fixture.path().join("sample.PY"), "").unwrap();
        let (app, mut view) = setup_fulgur_with_root(cx);
        view.update(|window, cx| {
            app.update(cx, |this, cx| {
                this.add_local_root(fixture.path().to_owned(), window, cx);
            });
        });
        draw(&mut view);
        let open = "workspace-icon-0-icons/folder-open.svg";
        let closed = "workspace-icon-0-icons/folder.svg";
        let file = "workspace-icon-1-icons/file-types/python.svg";
        assert!(view.debug_bounds(file).is_some());
        let icon = view.debug_bounds(open).unwrap();
        view.simulate_click(icon.center(), Modifiers::none());
        draw(&mut view);
        assert!(view.debug_bounds(file).is_none());
        let icon = view.debug_bounds(closed).unwrap();
        view.simulate_click(icon.center(), Modifiers::none());
        draw(&mut view);
        assert!(view.debug_bounds(open).is_some());
        assert!(view.debug_bounds(file).is_some());
    }

    #[gpui_kit::test]
    fn saved_connections_open_shells_only_when_writable(cx: &mut TestAppContext) {
        use super::SHELL_REQUESTS;
        use crate::fulgur::shared_state::SharedAppState;
        SHELL_REQUESTS.set(Some(Vec::new()));
        let (app, mut view) = setup_fulgur_with_root(cx);
        let (writable, read_only) = view.update(|_, cx| {
            app.update(cx, |this, cx| {
                let writable =
                    Profile::new("alpha".into(), "ssh://tester@fixture.invalid/srv", false)
                        .unwrap();
                let read_only =
                    Profile::new("beta".into(), "ssh://tester@fixture.invalid/srv", true).unwrap();
                this.install_profile(writable.clone()).unwrap();
                this.install_profile(read_only.clone()).unwrap();
                this.explorer.collapsed = false;
                cx.notify();
                (writable.id, read_only.id)
            })
        });
        draw(&mut view);
        click(&mut view, "explorer-tab-ssh");
        let rows = view.update(|_, cx| app.read(cx).explorer.entries());
        let row_of = |id: &str| {
            rows.iter()
                .position(|row| {
                    matches!(&row.entry.location, super::Location::Ssh { profile, .. } if profile == id)
                })
                .unwrap()
        };
        let selector = |row: usize, disabled: bool| -> &'static str {
            let suffix = if disabled { "-disabled" } else { "" };
            format!("open-ssh-shell-{row}{suffix}").leak()
        };
        let (open, blocked) = (row_of(&writable), row_of(&read_only));
        assert!(shown(&mut view, selector(open, false)));
        assert!(shown(&mut view, selector(blocked, true)));
        assert!(!shown(&mut view, selector(blocked, false)));

        // Clicking a disabled Shell neither connects nor previews the row.
        click(&mut view, selector(blocked, true));
        assert_eq!(SHELL_REQUESTS.with_borrow(Clone::clone), Some(vec![]));
        view.update(|_, cx| assert!(app.read(cx).explorer.selected.is_none()));
        click(&mut view, selector(open, false));
        assert_eq!(
            SHELL_REQUESTS.with_borrow(Clone::clone),
            Some(vec![writable])
        );
        view.update(|_, cx| assert!(app.read(cx).explorer.selected.is_none()));

        // A read-only session blocks every shell.
        view.update(|_, cx| {
            cx.update_global::<SharedAppState, _>(|shared, _| shared.read_only_session = true);
            app.update(cx, |_, cx| cx.notify());
        });
        draw(&mut view);
        assert!(shown(&mut view, selector(open, true)));
        assert!(shown(&mut view, selector(blocked, true)));
        SHELL_REQUESTS.set(None);
    }

    #[gpui_kit::test]
    fn ssh_config_button_shows_only_on_ssh_tab_and_fits_narrow_sidebar(cx: &mut TestAppContext) {
        let (app, mut view) = setup_fulgur_with_root(cx);
        view.update(|_, cx| {
            app.update(cx, |this, cx| {
                // Narrowest sidebar the workspace split allows, with no saved connections.
                this.settings.app_settings.explorer_width = 180;
                this.explorer.collapsed = false;
                cx.notify();
            });
        });
        draw(&mut view);
        assert!(shown(&mut view, "explorer-tab-files-selected"));
        assert!(shown(&mut view, "explorer-add-folder"));
        assert!(!shown(&mut view, "open-ssh-config"));

        click(&mut view, "explorer-tab-ssh");
        assert!(view.update(|_, cx| app.read(cx).explorer.profiles.is_empty()));
        assert!(shown(&mut view, "workspace-empty"));
        let editor = view.debug_bounds("workspace-editor").unwrap();
        for selector in [
            "explorer-add-ssh",
            "explorer-hidden-files",
            "open-ssh-config",
        ] {
            let bounds = view.debug_bounds(selector).expect(selector);
            assert!(
                bounds.right() <= editor.left(),
                "{selector} overflows: {bounds:?}"
            );
        }

        click(&mut view, "explorer-tab-git");
        assert!(shown(&mut view, "explorer-tab-git-selected"));
        assert!(!shown(&mut view, "open-ssh-config"));
    }

    #[gpui_kit::test]
    fn toolbar_toggles_are_icon_only_with_state_tooltips(cx: &mut TestAppContext) {
        use super::{hidden_files_tooltip, tr};
        use gpui_kit::component::ActiveTheme;
        use gpui_kit::test::TestWindowExt;

        let (app, mut view) = setup_fulgur_with_root(cx);
        view.update(|_, cx| {
            app.update(cx, |this, cx| {
                this.explorer.collapsed = false;
                cx.notify();
            });
        });
        draw(&mut view);
        click(&mut view, "explorer-tab-ssh");
        let hidden_before = view.update(|_, cx| app.read(cx).explorer.hidden);
        let config_tip = tr(
            "Open ~/.ssh/config, creating it if missing in a writable session.",
            "~/.ssh/config 파일을 엽니다. 쓰기 가능한 세션에서는 없으면 만듭니다.",
        );

        let check = |view: &mut VisualTestContext, hidden: bool| {
            view.update(|window, cx| {
                window.render_frame(cx);
                let toggle = window.find("hidden-files");
                assert_eq!(toggle.label(), Some(tr("Hidden", "숨김")));
                assert_eq!(toggle.checked(), Some(hidden), "{toggle:?}");
                assert_eq!(toggle.description(), Some(hidden_files_tooltip(hidden)));
                let config = window.find("open-ssh-config");
                assert_eq!(
                    config.label(),
                    Some(tr("Open ~/.ssh/config", "~/.ssh/config 열기"))
                );
                assert_eq!(config.description(), Some(config_tip));
                // Icon-only: a caption would widen the square hit target.
                for target in [&toggle, &config] {
                    let bounds = target.bounds();
                    assert_eq!(bounds.size.width, bounds.size.height, "{:?}", target.path());
                }
            });
        };
        check(&mut view, hidden_before);
        click(&mut view, "explorer-hidden-files");
        assert_eq!(
            view.update(|_, cx| app.read(cx).explorer.hidden),
            !hidden_before
        );
        check(&mut view, !hidden_before);
        click(&mut view, "explorer-hidden-files");
        check(&mut view, hidden_before);

        // Hovering paints the real tooltip popup; leaving removes it. A press keeps
        // a tooltip dismissed until the pointer leaves, so start from elsewhere.
        let popups = |view: &mut VisualTestContext, at: &'static str| {
            let point = view.debug_bounds(at).expect(at).center();
            view.simulate_mouse_move(point, None, Modifiers::none());
            draw(view);
            view.executor()
                .advance_clock(std::time::Duration::from_secs(1));
            draw(view);
            view.update(|window, cx| {
                let popover: gpui_kit::Background = cx.theme().tokens.popover.into();
                window
                    .painted_quads()
                    .iter()
                    .filter(|quad| quad.background == popover)
                    .count()
            })
        };
        let idle = popups(&mut view, "workspace-editor");
        for trigger in ["open-ssh-config", "explorer-hidden-files"] {
            assert!(
                popups(&mut view, trigger) > idle,
                "{trigger} shows no tooltip"
            );
            assert_eq!(popups(&mut view, "workspace-editor"), idle);
        }
    }

    #[gpui_kit::test]
    fn ssh_parent_and_rename_are_offered_only_on_workspace_roots(cx: &mut TestAppContext) {
        use super::{Action, Location};
        use crate::fulgur::explorer::model::Entry;
        let fixture = tempfile::tempdir().unwrap();
        let (app, mut view) = setup_fulgur_with_root(cx);
        let root = view.update(|window, cx| {
            app.update(cx, |this, cx| {
                this.add_local_root(fixture.path().to_owned(), window, cx);
                let profile = Profile::new(
                    "alpha".into(),
                    "ssh://tester@fixture.invalid/srv/app",
                    false,
                )
                .unwrap();
                let root = this.install_profile(profile).unwrap();
                // A favorite copy of the root renders first and must stay control-free.
                this.explorer.favorites.push(
                    Entry {
                        location: root.clone(),
                        name: "alpha".into(),
                        directory: true,
                    }
                    .into(),
                );
                this.explorer.collapsed = false;
                this.explorer.tree_rows = None;
                cx.notify();
                root
            })
        });
        draw(&mut view);
        assert!(!shown(&mut view, "ssh-parent-0"), "local root has no Up");
        click(&mut view, "explorer-tab-ssh");
        assert!(shown(&mut view, "open-ssh-shell-1"));
        assert!(!shown(&mut view, "ssh-parent-1"), "collapsed root hides Up");

        view.update(|_, cx| {
            app.update(cx, |this, cx| {
                this.explorer.expanded.insert(root.clone());
                this.explorer.tree_rows = None;
                cx.notify();
            });
        });
        draw(&mut view);
        let can_go = view.update(|_, cx| app.read(cx).explorer.can_go_to_ssh_parent(&root));
        assert!(can_go, "/srv/app has a parent");
        assert!(shown(&mut view, "ssh-parent-1"));
        assert!(shown(&mut view, "ssh-root-path-1"));
        assert!(
            !shown(&mut view, "ssh-root-path-0"),
            "favorite copy shows no path"
        );
        assert!(!shown(&mut view, "ssh-parent-0"), "favorite copy has no Up");

        let entry = view.update(|_, cx| app.read(cx).explorer.workspace_row(&root).entry);
        let actions: Vec<_> = view.update(|_, cx| {
            let explorer = &app.read(cx).explorer;
            explorer
                .ssh_root_actions(&entry)
                .into_iter()
                .map(|(a, _)| a)
                .collect()
        });
        assert_eq!(
            actions,
            vec![Action::GoToSshParent, Action::RenameSshConnection]
        );
        let local = Entry {
            location: Location::Local(fixture.path().to_owned()),
            name: "local".into(),
            directory: true,
        };
        assert!(view.update(|_, cx| app.read(cx).explorer.ssh_root_actions(&local).is_empty()));

        // Menu ends Go to parent folder, Rename SSH connection…, Delete saved SSH connection….
        let point = view.debug_bounds("workspace-row-1").unwrap().center();
        view.simulate_mouse_down(point, MouseButton::Right, Modifiers::none());
        view.simulate_mouse_up(point, MouseButton::Right, Modifiers::none());
        draw(&mut view);
        view.simulate_keystrokes("up up enter");
        draw(&mut view);
        // Choosing Rename opens the name dialog; Cancel leaves the saved name alone.
        assert!(shown(&mut view, "rename-ssh-connection"));
        view.update(|window, cx| assert!(window.has_active_dialog(cx)));
        view.simulate_keystrokes("escape");
        draw(&mut view);
        view.update(|window, cx| {
            assert!(!window.has_active_dialog(cx));
            let explorer = &app.read(cx).explorer;
            assert_eq!(explorer.profiles.values().next().unwrap().alias, "alpha");
        });
    }

    fn open_row_menu(view: &mut VisualTestContext, row: &'static str) {
        let point = view.debug_bounds(row).expect(row).center();
        view.simulate_mouse_down(point, MouseButton::Right, Modifiers::none());
        view.simulate_mouse_up(point, MouseButton::Right, Modifiers::none());
        draw(view);
    }

    #[gpui_kit::test]
    fn path_actions_target_the_right_clicked_row(cx: &mut TestAppContext) {
        use super::{Action, tr};
        use crate::fulgur::explorer::dialogs::FileManagerRequest;

        let fixture = tempfile::tempdir().unwrap();
        let root = fixture.path().canonicalize().unwrap();
        let folder = root.join("작업 폴더");
        let file = root.join("작업 파일.txt");
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(&file, "").unwrap();
        let (app, mut view) = setup_fulgur_with_root(cx);
        view.update(|window, cx| {
            cx.set_global(FileManagerRequest::default());
            app.update(cx, |this, cx| {
                this.add_local_root(root.clone(), window, cx);
                let profile = Profile::new(
                    "fixture".into(),
                    "ssh://tester@fixture.invalid:2222/work",
                    true,
                )
                .unwrap();
                this.install_profile(profile).unwrap();
            });
        });
        draw(&mut view);

        let actions = |view: &mut VisualTestContext, index: usize| {
            view.update(|_, cx| {
                let explorer = &app.read(cx).explorer;
                explorer.entry_actions(&explorer.pane_entries()[index].entry)
            })
        };
        let copy_folder = tr("Copy folder path", "폴더 경로 복사");
        for (index, row, path, label) in [
            (0, "workspace-row-0", root, copy_folder),
            (1, "workspace-row-1", folder, copy_folder),
            (
                2,
                "workspace-row-2",
                file,
                tr("Copy file path", "파일 경로 복사"),
            ),
        ] {
            let menu = actions(&mut view, index);
            assert_eq!(menu[2].0, Action::OpenFolderLocation);
            assert_eq!(menu[3], (Action::Copy, label));
            open_row_menu(&mut view, row);
            view.simulate_keystrokes("down down down enter");
            draw(&mut view);
            let requested = view.update(|_, cx| cx.global::<FileManagerRequest>().0.take());
            assert_eq!(requested.as_ref(), Some(&path));

            open_row_menu(&mut view, row);
            view.simulate_keystrokes("down down down down enter");
            draw(&mut view);
            assert_eq!(clipboard(&mut view).as_deref(), path.to_str());
        }

        click(&mut view, "explorer-tab-ssh");
        let menu = actions(&mut view, 0);
        assert!(!menu.iter().any(|(a, _)| *a == Action::OpenFolderLocation));
        assert_eq!(menu[2], (Action::Copy, copy_folder));
        open_row_menu(&mut view, "workspace-row-0");
        view.simulate_keystrokes("down down down enter");
        draw(&mut view);
        assert_eq!(
            clipboard(&mut view).as_deref(),
            Some("ssh://tester@fixture.invalid:2222/work")
        );
    }

    fn row_names(view: &mut VisualTestContext, app: &gpui_kit::Entity<Fulgur>) -> Vec<String> {
        view.update(|_, cx| {
            let explorer = &app.read(cx).explorer;
            explorer
                .pane_entries()
                .into_iter()
                .map(|row| row.entry.name)
                .collect()
        })
    }

    #[gpui_kit::test]
    fn favorite_folder_rows_rename_their_display_name_only(cx: &mut TestAppContext) {
        use super::{Action, Location, TreeRoot, TreeRow};
        use crate::fulgur::explorer::model::Entry;
        let fixture = tempfile::tempdir().unwrap();
        let docs = fixture.path().join("docs");
        std::fs::create_dir_all(docs.join("inner")).unwrap();
        std::fs::write(fixture.path().join("notes.txt"), "").unwrap();
        let (app, mut view) = setup_fulgur_with_root(cx);
        let ssh_root = view.update(|window, cx| {
            app.update(cx, |this, cx| {
                this.add_local_root(fixture.path().to_owned(), window, cx);
                let profile =
                    Profile::new("alpha".into(), "ssh://tester@fixture.invalid/srv", false)
                        .unwrap();
                let root = this.install_profile(profile).unwrap();
                for (location, name, directory) in [
                    (Location::Local(docs.clone()), "docs", true),
                    (
                        Location::Local(fixture.path().join("notes.txt")),
                        "notes.txt",
                        false,
                    ),
                    (root.clone(), "alpha", true),
                ] {
                    this.explorer.favorites.push(
                        Entry {
                            location,
                            name: name.into(),
                            directory,
                        }
                        .into(),
                    );
                }
                this.explorer.collapsed = false;
                this.explorer.tree_rows = None;
                cx.notify();
                root
            })
        });
        draw(&mut view);

        // Files rows: favorite docs, favorite notes.txt, workspace root, then its children.
        let offers = |view: &mut VisualTestContext, row: &TreeRow| {
            view.update(|_, cx| {
                app.read(cx)
                    .explorer
                    .favorite_folder_actions(row)
                    .iter()
                    .any(|(action, _)| *action == Action::RenameFavoriteFolder)
            })
        };
        let rows = view.update(|_, cx| app.read(cx).explorer.pane_entries());
        assert!(matches!(rows[0].root.as_ref(), TreeRoot::Favorite(_)));
        assert!(offers(&mut view, &rows[0]), "favorite folder");
        assert!(!offers(&mut view, &rows[1]), "favorite file");
        for row in &rows[2..] {
            assert!(
                !offers(&mut view, row),
                "workspace row {:?}",
                row.entry.name
            );
        }
        let child = TreeRow {
            depth: 1,
            ssh_connection: false,
            entry: Entry {
                location: Location::Local(docs.join("inner")),
                name: "inner".into(),
                directory: true,
            },
            ..rows[0].clone()
        };
        assert!(!offers(&mut view, &child), "row inside a favorite");

        // Open, Toggle favorite, Rename favorite folder…: the prefilled name is kept.
        open_row_menu(&mut view, "workspace-row-0");
        view.simulate_keystrokes("down down down enter");
        draw(&mut view);
        assert!(shown(&mut view, "rename-favorite-folder"));
        view.simulate_keystrokes("secondary-right");
        view.simulate_input(" 2");
        view.simulate_keystrokes("enter");
        draw(&mut view);
        view.update(|window, cx| assert!(!window.has_active_dialog(cx)));
        let names = row_names(&mut view, &app);
        assert_eq!(names[0], "docs 2");
        assert_eq!(names[3], "docs", "the workspace folder keeps its name");
        assert!(docs.is_dir(), "the folder itself is not renamed");

        // The connection's favorite copy offers it too; Cancel keeps both names.
        click(&mut view, "explorer-tab-ssh");
        let rows = view.update(|_, cx| app.read(cx).explorer.pane_entries());
        assert!(matches!(rows[0].root.as_ref(), TreeRoot::Favorite(_)));
        assert!(rows[0].ssh_connection);
        assert!(offers(&mut view, &rows[0]), "connection favorite");
        assert!(!offers(&mut view, &rows[1]), "connection root");
        let root_actions: Vec<_> = view.update(|_, cx| {
            let explorer = &app.read(cx).explorer;
            explorer
                .entry_actions(&rows[0].entry)
                .into_iter()
                .map(|(a, _)| a)
                .collect()
        });
        assert!(root_actions.contains(&Action::Remove), "{root_actions:?}");
        open_row_menu(&mut view, "workspace-row-0");
        view.simulate_keystrokes("down down down enter");
        draw(&mut view);
        assert!(shown(&mut view, "rename-favorite-folder"));
        view.simulate_input("ignored");
        view.simulate_keystrokes("escape");
        draw(&mut view);
        view.update(|window, cx| {
            assert!(!window.has_active_dialog(cx));
            let explorer = &app.read(cx).explorer;
            assert_eq!(explorer.profiles.values().next().unwrap().alias, "alpha");
            assert!(explorer.favorites.iter().any(|f| f.location == ssh_root));
        });
        assert_eq!(row_names(&mut view, &app), vec!["alpha", "alpha"]);
    }

    #[test]
    fn shell_block_reasons_differ_by_cause() {
        use super::ShellBlock;
        assert_ne!(ShellBlock::Profile.reason(), ShellBlock::Session.reason());
    }
}
