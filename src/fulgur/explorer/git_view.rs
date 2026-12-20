// Modified for Fun Editor. Original Fulgur license and notices apply.
//! Git pane rendering and the read-only diff dialog. Git work runs in `git_panel`.
use super::{Fulgur, git_panel::GitAction, tr};
use crate::fulgur::{
    git::{GitChange, GitKind},
    i18n::format,
};
use gpui_kit::component::{
    ActiveTheme, Disableable, Icon, Sizable, StyledExt, WindowExt,
    button::{Button, ButtonVariant, ButtonVariants, DropdownButton},
    dialog::DialogButtonProps,
    h_flex,
    input::Input,
    menu::{ContextMenuExt, PopupMenu, PopupMenuItem},
    scroll::ScrollableElement,
    tooltip::Tooltip,
    v_flex,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    AnyElement, App, ClipboardItem, Context, Hsla, InteractiveElement, IntoElement,
    ListHorizontalSizingBehavior, ParentElement, Role, SharedString, StatefulInteractiveElement,
    Styled, UniformListScrollHandle, WeakEntity, Window, div, px, uniform_list,
};
use std::{path::Path, rc::Rc, sync::Arc};

const TAB_WIDTH: usize = 4;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum DiffLine {
    Header,
    Hunk,
    Added,
    Removed,
    Context,
}

impl DiffLine {
    fn name(self) -> &'static str {
        match self {
            Self::Header => "header",
            Self::Hunk => "hunk",
            Self::Added => "added",
            Self::Removed => "removed",
            Self::Context => "context",
        }
    }
}

/// Classify unified diff lines. `+++`/`---` count as headers only before the first hunk,
/// so removed lines that start with `--` stay removed lines.
fn diff_lines(text: &str) -> Vec<(DiffLine, SharedString)> {
    let mut in_hunk = false;
    let body = text.strip_suffix('\n').unwrap_or(text);
    if body.is_empty() {
        return Vec::new();
    }
    body.split('\n')
        .map(|raw| {
            let line = raw.strip_suffix('\r').unwrap_or(raw);
            let kind = if line.starts_with("diff ") {
                in_hunk = false;
                DiffLine::Header
            } else if line.starts_with("@@") {
                in_hunk = true;
                DiffLine::Hunk
            } else if !in_hunk || line.starts_with('\\') {
                DiffLine::Header
            } else if line.starts_with('+') {
                DiffLine::Added
            } else if line.starts_with('-') {
                DiffLine::Removed
            } else {
                DiffLine::Context
            };
            (kind, expand_tabs(line).into())
        })
        .collect()
}

/// Keep indentation visible: tabs become spaces at fixed stops, other whitespace stays.
fn expand_tabs(line: &str) -> String {
    if !line.contains('\t') {
        return line.to_owned();
    }
    let mut out = String::with_capacity(line.len() + TAB_WIDTH);
    let mut column = 0;
    for ch in line.chars() {
        if ch == '\t' {
            let width = TAB_WIDTH - column % TAB_WIDTH;
            out.extend(std::iter::repeat_n(' ', width));
            column += width;
        } else {
            out.push(ch);
            column += 1;
        }
    }
    out
}

/// One-letter status like `git status --short`; the localized label goes to tooltips.
fn status_code(kind: GitKind) -> &'static str {
    match kind {
        GitKind::Added => "A",
        GitKind::Modified => "M",
        GitKind::Deleted => "D",
        GitKind::Renamed => "R",
        GitKind::Copied => "C",
        GitKind::Untracked => "?",
        GitKind::Conflict => "U",
        GitKind::TypeChanged => "T",
    }
}

fn status_color(kind: GitKind, cx: &App) -> Hsla {
    let theme = cx.theme();
    match kind {
        GitKind::Added | GitKind::Untracked | GitKind::Copied => theme.success,
        GitKind::Deleted | GitKind::Conflict => theme.danger,
        GitKind::Renamed | GitKind::TypeChanged => theme.info,
        GitKind::Modified => theme.warning,
    }
}

fn run_action(view: &WeakEntity<Fulgur>, action: GitAction, window: &mut Window, cx: &mut App) {
    let _ = view.update(cx, |this, cx| this.git_action(action, window, cx));
}

/// Run `f` only while the Git pane still shows the snapshot the menu was built from.
fn with_fresh_git(
    view: &WeakEntity<Fulgur>,
    generation: u64,
    cx: &mut App,
    f: impl FnOnce(&mut Fulgur, &mut Context<Fulgur>),
) {
    let _ = view.update(cx, |this, cx| {
        if this.git_menu_generation() == generation {
            f(this, cx);
        }
    });
}

/// What confirming "Stop Tracking and Ignore" does to the next commit, by change kind.
fn untrack_effect(change: &GitChange) -> String {
    match (change.kind, &change.original) {
        (GitKind::Added | GitKind::Copied, _) => tr(
            "The new file stays on disk and is added to .gitignore. It will be excluded from the next commit.",
            "새 파일은 디스크에 그대로 남고 .gitignore에 추가됩니다. 다음 커밋에서 제외됩니다.",
        )
        .to_owned(),
        (GitKind::Renamed, Some(original)) => {
            let original = original.to_string_lossy();
            format(
                format_args!(
                    "The file stays on disk and is added to .gitignore. Deletion of the original repository path {original} is staged for the next commit."
                ),
                format_args!(
                    "파일은 디스크에 그대로 남고 .gitignore에 추가됩니다. 원래 저장소 경로 {original}의 삭제가 다음 커밋을 위해 스테이징됩니다."
                ),
            )
        }
        _ => tr(
            "The file stays on disk and is added to .gitignore. Its removal from the repository is staged for the next commit.",
            "파일은 디스크에 그대로 남고 .gitignore에 추가됩니다. 저장소에서의 삭제는 다음 커밋을 위해 스테이징됩니다.",
        )
        .to_owned(),
    }
}

/// Right-click menu for one changed file. Repository actions are re-checked against
/// `generation` when chosen, so a menu left open across a refresh never acts on a new tree.
fn git_change_menu(
    menu: PopupMenu,
    view: &WeakEntity<Fulgur>,
    change: &GitChange,
    generation: u64,
    cx: &App,
) -> PopupMenu {
    let Some(owner) = view.upgrade() else {
        return menu;
    };
    let this = owner.read(cx);
    let git = &this.explorer.git;
    let stale = this.git_menu_generation() != generation;
    let repo_blocked = stale || git.busy;
    let write_blocked = repo_blocked || git.read_only;
    let diff = {
        let (view, change) = (view.clone(), change.clone());
        PopupMenuItem::new(tr("Show Changes", "변경 내용 보기"))
            .disabled(repo_blocked)
            .on_click(move |_, w, cx| {
                let change = change.clone();
                with_fresh_git(&view, generation, cx, |this, cx| {
                    this.git_diff(change, w, cx);
                });
            })
    };
    let open = change.present.then(|| {
        let (view, change) = (view.clone(), change.clone());
        PopupMenuItem::new(tr("Open File", "파일 열기"))
            .disabled(repo_blocked)
            .on_click(move |_, w, cx| {
                let change = change.clone();
                with_fresh_git(&view, generation, cx, |this, cx| {
                    this.git_open_original(change, w, cx);
                });
            })
    });
    let copy = {
        let path = change.path.to_string_lossy().into_owned();
        PopupMenuItem::new(tr(
            "Copy Repository-Relative Path",
            "저장소 기준 상대 경로 복사",
        ))
        .on_click(move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(path.clone())))
    };
    let ignore = change.can_ignore().then(|| {
        let (view, change) = (view.clone(), change.clone());
        let untracked = change.kind == GitKind::Untracked;
        let label = if untracked {
            tr("Add to .gitignore", ".gitignore에 추가")
        } else {
            tr("Stop Tracking and Ignore…", "추적 중단 후 무시…")
        };
        PopupMenuItem::new(label)
            .disabled(write_blocked)
            .on_click(move |_, w, cx| {
                let change = change.clone();
                with_fresh_git(&view, generation, cx, |this, cx| {
                    if untracked {
                        this.git_ignore(change, generation, w, cx);
                    } else {
                        Fulgur::confirm_git_untrack(change, generation, w, cx);
                    }
                });
            })
    });
    let menu = menu.item(diff);
    let menu = match open {
        Some(open) => menu.item(open),
        None => menu,
    };
    let menu = menu.item(copy);
    match ignore {
        Some(ignore) => menu.separator().item(ignore),
        None => menu,
    }
}

impl Fulgur {
    pub(super) fn render_git_pane(&self, cx: &Context<Self>) -> AnyElement {
        let git = &self.explorer.git;
        let busy = git.busy;
        let notice = git.notice.clone().map(|text| {
            div()
                .id("git-notice")
                .role(Role::Status)
                .px_2()
                .py_1()
                .text_xs()
                .text_color(cx.theme().foreground)
                .child(text)
        });
        let progress = busy.then(|| {
            h_flex()
                .id("git-progress")
                .debug_selector(|| "git-progress".into())
                .role(Role::Status)
                .px_2()
                .gap_1()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(
                    Icon::default()
                        .path("icons/loader-circle.svg")
                        .size(px(12.)),
                )
                .child(tr("Working…", "작업 중…"))
        });
        let body = match &git.snapshot {
            Some(_) => self.render_git_repository(cx),
            None => self.render_git_placeholder(cx),
        };
        v_flex()
            .id("git-pane")
            .debug_selector(|| "git-pane".into())
            .role(Role::TabPanel)
            .aria_label("Git")
            .flex_1()
            .min_h_0()
            .children(progress)
            .children(notice)
            .child(body)
            .into_any_element()
    }

    fn render_git_placeholder(&self, cx: &Context<Self>) -> AnyElement {
        let busy = self.explorer.git.busy;
        let (title, hint) = if busy {
            (tr("Loading repository…", "저장소를 불러오는 중…"), None)
        } else {
            (
                tr("No Git repository", "Git 저장소 없음"),
                Some(tr(
                    "Open a file or select a folder inside a Git working tree.",
                    "Git 작업 트리 안의 파일을 열거나 폴더를 선택하세요.",
                )),
            )
        };
        v_flex()
            .id("git-empty")
            .debug_selector(move || format!("git-empty-{}", if busy { "loading" } else { "none" }))
            .p_2()
            .gap_2()
            .text_sm()
            .child(div().font_semibold().child(title))
            .children(hint.map(|hint| {
                div()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child(hint)
            }))
            .child(
                Button::new("git-refresh")
                    .small()
                    .ghost()
                    .label(tr("Refresh", "새로 고침"))
                    .disabled(busy)
                    .on_click(cx.listener(|this, _, w, cx| this.refresh_git(w, cx))),
            )
            .into_any_element()
    }

    fn render_git_repository(&self, cx: &Context<Self>) -> AnyElement {
        let git = &self.explorer.git;
        let Some(snapshot) = &git.snapshot else {
            return div().into_any_element();
        };
        let (busy, read_only) = (git.busy, git.read_only);
        let mutate_blocked = busy || read_only;
        let changes = Arc::clone(&snapshot.changes);
        let conflict = changes.iter().any(|c| c.kind == GitKind::Conflict);
        let message_empty = git
            .message
            .as_ref()
            .is_none_or(|m| m.read(cx).value().trim().is_empty());
        let can_commit = !mutate_blocked && !conflict && !message_empty && !changes.is_empty();
        let repository = snapshot.root.file_name().map_or_else(
            || snapshot.root.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        );
        let branch = if snapshot.branch.is_empty() {
            tr("Detached HEAD", "분리된 HEAD").to_owned()
        } else {
            snapshot.branch.clone()
        };
        let muted = cx.theme().muted_foreground;
        let summary = v_flex()
            .id("git-summary")
            .px_2()
            .py_1()
            .gap(px(2.))
            .text_sm()
            .child(
                h_flex()
                    .gap_1()
                    .items_center()
                    .child(
                        div()
                            .id("git-repository")
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_semibold()
                            .child(repository)
                            .tooltip({
                                let root: SharedString = snapshot.root.display().to_string().into();
                                move |window, cx| Tooltip::new(root.clone()).build(window, cx)
                            }),
                    )
                    .child(
                        Button::new("git-refresh")
                            .xsmall()
                            .ghost()
                            .flex_shrink_0()
                            .label(tr("Refresh", "새로 고침"))
                            .disabled(busy)
                            .on_click(cx.listener(|this, _, w, cx| this.refresh_git(w, cx))),
                    ),
            )
            .child(
                div()
                    .id("git-branch")
                    .debug_selector(|| "git-branch".into())
                    .truncate()
                    .text_xs()
                    .aria_label(format(
                        format_args!("Branch {branch}"),
                        format_args!("브랜치 {branch}"),
                    ))
                    .child(branch.clone()),
            )
            .child(self.render_git_upstream(cx))
            .when(snapshot.unborn, |el| {
                el.child(
                    div()
                        .text_xs()
                        .text_color(muted)
                        .child(tr("No commits yet", "아직 커밋 없음")),
                )
            });
        let view = cx.entity().downgrade();
        let sync = DropdownButton::new("git-sync")
            .small()
            .disabled(mutate_blocked)
            .menu_accessibility_label(tr("More Git actions", "추가 Git 작업"))
            .button(
                Button::new("git-sync-button")
                    .label(tr("Sync", "동기화"))
                    .tooltip(tr("Pull, then push", "가져온 뒤 푸시"))
                    .disabled(mutate_blocked)
                    .on_click(
                        cx.listener(|this, _, w, cx| this.git_action(GitAction::Sync, w, cx)),
                    ),
            )
            .dropdown_menu(move |menu, _, _| {
                let pull = view.clone();
                let push = view.clone();
                menu.item(
                    PopupMenuItem::new(tr("Pull", "가져오기"))
                        .disabled(mutate_blocked)
                        .on_click(move |_, w, cx| run_action(&pull, GitAction::Pull, w, cx)),
                )
                .item(
                    PopupMenuItem::new(tr("Push", "푸시"))
                        .disabled(mutate_blocked)
                        .on_click(move |_, w, cx| run_action(&push, GitAction::Push, w, cx)),
                )
            });
        let commit_hint = if read_only {
            Some(tr(
                "Read-only connection: Git changes are disabled.",
                "읽기 전용 연결: Git 변경이 비활성화되었습니다.",
            ))
        } else if conflict {
            Some(tr(
                "Resolve conflicts before committing.",
                "커밋하기 전에 충돌을 해결하세요.",
            ))
        } else {
            None
        };
        let count = changes.len();
        let commit = v_flex()
            .id("git-commit")
            .px_2()
            .py_1()
            .gap_1()
            .children(git.message.as_ref().map(|m| Input::new(m).small()))
            .child(
                Button::new("git-commit-all")
                    .debug_selector(move || {
                        format!(
                            "git-commit-all-{}",
                            if can_commit { "ready" } else { "blocked" }
                        )
                    })
                    .small()
                    .primary()
                    .w_full()
                    .label(format(
                        format_args!("Commit All ({count})"),
                        format_args!("모두 커밋 ({count})"),
                    ))
                    .disabled(!can_commit)
                    .on_click(
                        cx.listener(|this, _, w, cx| this.git_action(GitAction::Commit, w, cx)),
                    ),
            )
            .children(commit_hint.map(|hint| {
                div()
                    .id("git-commit-hint")
                    .debug_selector(|| "git-commit-hint".into())
                    .role(Role::Status)
                    .text_xs()
                    .text_color(cx.theme().warning)
                    .child(hint)
            }));
        let changes_header = h_flex()
            .px_2()
            .h_6()
            .items_center()
            .text_xs()
            .font_semibold()
            .text_color(muted)
            .child(format(
                format_args!("Changes ({count})"),
                format_args!("변경 사항 ({count})"),
            ));
        let list: AnyElement = if changes.is_empty() {
            div()
                .id("git-clean")
                .debug_selector(|| "git-clean".into())
                .px_2()
                .text_xs()
                .text_color(muted)
                .child(tr("Working tree clean", "작업 트리가 깨끗합니다"))
                .into_any_element()
        } else {
            self.render_git_changes(changes, cx)
        };
        v_flex()
            .flex_1()
            .min_h_0()
            .child(summary)
            .child(h_flex().px_2().pb_1().child(sync))
            .child(commit)
            .child(changes_header)
            .child(list)
            .into_any_element()
    }

    fn render_git_upstream(&self, cx: &Context<Self>) -> AnyElement {
        let Some(snapshot) = &self.explorer.git.snapshot else {
            return div().into_any_element();
        };
        let theme = cx.theme();
        let Some(upstream) = snapshot.upstream.clone() else {
            return div()
                .id("git-upstream")
                .text_xs()
                .text_color(theme.muted_foreground)
                .child(tr("No upstream", "업스트림 없음"))
                .into_any_element();
        };
        let (ahead, behind) = (snapshot.ahead, snapshot.behind);
        h_flex()
            .id("git-upstream")
            .debug_selector(move || format!("git-upstream-+{ahead}-{behind}"))
            .gap_1()
            .text_xs()
            .aria_label(format(
                format_args!("Upstream {upstream}, {ahead} ahead, {behind} behind"),
                format_args!("업스트림 {upstream}, 앞섬 {ahead}, 뒤처짐 {behind}"),
            ))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(theme.muted_foreground)
                    .child(upstream.clone()),
            )
            .child(
                div()
                    .id("git-ahead")
                    .flex_shrink_0()
                    .text_color(theme.success)
                    .child(format!("+{ahead}"))
                    .tooltip(|window, cx| {
                        Tooltip::new(tr("Commits to push", "푸시할 커밋")).build(window, cx)
                    }),
            )
            .child(
                div()
                    .id("git-behind")
                    .flex_shrink_0()
                    .text_color(theme.danger)
                    .child(format!("-{behind}"))
                    .tooltip(|window, cx| {
                        Tooltip::new(tr("Commits to pull", "가져올 커밋")).build(window, cx)
                    }),
            )
            .into_any_element()
    }

    fn render_git_changes(
        &self,
        changes: Arc<[crate::fulgur::git::GitChange]>,
        cx: &Context<Self>,
    ) -> AnyElement {
        let view = cx.entity().downgrade();
        let hover = cx.theme().secondary;
        let busy = self.explorer.git.busy;
        let generation = self.git_menu_generation();
        let list = uniform_list("git-changes", changes.len(), move |range, _, cx| {
            range
                .map(|i| {
                    let change = &changes[i];
                    let label = change.kind.label();
                    let path = change.path.display().to_string();
                    let title: SharedString = match &change.original {
                        Some(original) => format!("{} → {path}", original.display()),
                        None => path.clone(),
                    }
                    .into();
                    let diff_view = view.clone();
                    let diff_change = change.clone();
                    let row_view = view.clone();
                    let row_change = change.clone();
                    let menu_view = view.clone();
                    let menu_change = change.clone();
                    let code = status_code(change.kind);
                    h_flex()
                        .id(("git-change", i))
                        .debug_selector(move || format!("git-change-{i}-{code}"))
                        .role(Role::ListItem)
                        .aria_label(format!("{label}: {title}"))
                        .h(px(25.))
                        .w_full()
                        .px_2()
                        .gap_1()
                        .items_center()
                        .text_sm()
                        .cursor_pointer()
                        .hover(move |s| s.bg(hover))
                        .child(
                            div()
                                .id(("git-change-kind", i))
                                .w(px(12.))
                                .flex_shrink_0()
                                .font_semibold()
                                .text_color(status_color(change.kind, cx))
                                .child(code)
                                .tooltip(move |window, cx| Tooltip::new(label).build(window, cx)),
                        )
                        .child(
                            div()
                                .id(("git-change-path", i))
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .child(path)
                                .tooltip({
                                    let title = title.clone();
                                    move |window, cx| Tooltip::new(title.clone()).build(window, cx)
                                }),
                        )
                        .child(
                            Button::new(("git-diff", i))
                                .debug_selector(move || format!("git-diff-{i}"))
                                .xsmall()
                                .ghost()
                                .flex_shrink_0()
                                .label(tr("Diff", "비교"))
                                .tooltip(tr("Show changes", "변경 내용 보기"))
                                .disabled(busy)
                                .on_click(move |_, w, cx| {
                                    cx.stop_propagation();
                                    let change = diff_change.clone();
                                    let _ = diff_view
                                        .update(cx, |this, cx| this.git_diff(change, w, cx));
                                }),
                        )
                        .when(change.present, |row| {
                            let open_view = view.clone();
                            let open_change = change.clone();
                            row.child(
                                Button::new(("git-open", i))
                                    .debug_selector(move || format!("git-open-{i}"))
                                    .xsmall()
                                    .ghost()
                                    .flex_shrink_0()
                                    .label(tr("Open", "열기"))
                                    .tooltip(tr("Open file", "파일 열기"))
                                    .on_click(move |_, w, cx| {
                                        cx.stop_propagation();
                                        let change = open_change.clone();
                                        let _ = open_view.update(cx, |this, cx| {
                                            this.git_open_original(change, w, cx);
                                        });
                                    }),
                            )
                        })
                        .on_click(move |_, w, cx| {
                            if busy {
                                return;
                            }
                            let change = row_change.clone();
                            let _ = row_view.update(cx, |this, cx| this.git_diff(change, w, cx));
                        })
                        .context_menu(move |menu, _, cx| {
                            git_change_menu(menu, &menu_view, &menu_change, generation, cx)
                        })
                })
                .collect()
        })
        .track_scroll(&self.explorer.git_scroll)
        .flex_1()
        .min_h_0();
        v_flex()
            .id("git-change-list")
            .role(Role::List)
            .aria_label(tr("Changes", "변경 사항"))
            .relative()
            .flex_1()
            .min_h_0()
            .child(list)
            .vertical_scrollbar(&self.explorer.git_scroll)
            .into_any_element()
    }

    /// Confirm before a tracked file leaves the index. Cancel or Escape writes nothing;
    /// the backend re-checks the snapshot and target before touching the repository.
    fn confirm_git_untrack(
        change: GitChange,
        generation: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let path: SharedString = change.path.to_string_lossy().into_owned().into();
        let effect: SharedString = untrack_effect(&change).into();
        let owner = cx.entity().downgrade();
        window.open_alert_dialog(cx, move |dialog, _, _| {
            let owner = owner.clone();
            let change = change.clone();
            dialog
                .title(tr(
                    "Stop tracking and ignore this file?",
                    "이 파일의 추적을 중단하고 무시할까요?",
                ))
                .child(
                    div()
                        .id("git-untrack-path")
                        .debug_selector(|| "git-untrack-path".into())
                        .font_semibold()
                        .child(path.clone()),
                )
                .child(
                    div()
                        .id("git-untrack-effect")
                        .debug_selector(|| "git-untrack-effect".into())
                        .child(effect.clone()),
                )
                .button_props(
                    DialogButtonProps::default()
                        .show_cancel(true)
                        .cancel_text(tr("Cancel", "취소"))
                        .ok_text(tr("Stop Tracking and Ignore", "추적 중단 후 무시"))
                        .ok_variant(ButtonVariant::Danger),
                )
                .on_ok(move |_, window, cx| {
                    let change = change.clone();
                    let _ = owner.update(cx, |_, cx| {
                        cx.defer_in(window, move |this, window, cx| {
                            if this.git_menu_generation() == generation {
                                this.git_ignore(change, generation, window, cx);
                            }
                        });
                    });
                    true
                })
        });
    }

    /// Show a unified diff in a read-only, scrollable dialog. It never opens an editor tab.
    pub(super) fn show_git_diff(
        path: &Path,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let title: SharedString = path.display().to_string().into();
        let lines = Rc::new(diff_lines(text));
        let scroll = UniformListScrollHandle::new();
        window.open_dialog(cx, move |dialog, window, cx| {
            let viewport = window.viewport_size();
            let width = (viewport.width - px(48.)).clamp(px(240.), px(960.));
            let height = (viewport.height * 0.6).max(px(160.));
            let theme = cx.theme();
            let mono = theme.mono_font_family.clone();
            let colors = (
                theme.success,
                theme.danger,
                theme.info,
                theme.muted_foreground,
                theme.foreground,
            );
            let rows = Rc::clone(&lines);
            let content: AnyElement = if rows.is_empty() {
                div()
                    .debug_selector(|| "git-diff-empty".into())
                    .text_sm()
                    .text_color(colors.3)
                    .child(tr("No textual changes.", "텍스트 변경 사항이 없습니다."))
                    .into_any_element()
            } else {
                let list = uniform_list("git-diff-lines", rows.len(), move |range, _, _| {
                    let (added, removed, hunk, muted, text) = colors;
                    range
                        .map(|i| {
                            let (kind, line) = &rows[i];
                            let kind = *kind;
                            let (fg, bg) = match kind {
                                DiffLine::Added => (added, Some(added.opacity(0.15))),
                                DiffLine::Removed => (removed, Some(removed.opacity(0.15))),
                                DiffLine::Hunk => (hunk, None),
                                DiffLine::Header => (muted, None),
                                DiffLine::Context => (text, None),
                            };
                            div()
                                .id(("git-diff-line", i))
                                .debug_selector(move || {
                                    format!("git-diff-line-{i}-{}", kind.name())
                                })
                                .h(px(18.))
                                .min_w_full()
                                .px_2()
                                .whitespace_nowrap()
                                .text_color(fg)
                                .when_some(bg, Styled::bg)
                                .child(if line.is_empty() {
                                    SharedString::new_static(" ")
                                } else {
                                    line.clone()
                                })
                        })
                        .collect()
                })
                .with_horizontal_sizing_behavior(ListHorizontalSizingBehavior::Unconstrained)
                .track_scroll(&scroll)
                .size_full();
                div()
                    .id("git-diff")
                    .debug_selector(|| "git-diff".into())
                    .role(Role::Document)
                    .aria_label(tr("Diff", "비교"))
                    .relative()
                    .h(height)
                    .w_full()
                    .font_family(mono)
                    .text_xs()
                    .border_1()
                    .border_color(theme.border)
                    .rounded(theme.radius)
                    .child(list)
                    .vertical_scrollbar(&scroll)
                    .into_any_element()
            };
            dialog
                .title(div().truncate().child(title.clone()))
                .w(width)
                .keyboard(true)
                .child(content)
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diff_lines_mark_changes_and_keep_whitespace() {
        let text = "diff --git a/x b/x\n--- a/x\n+++ b/x\n@@ -1,2 +1,2 @@\n \tkeep  \n-old\n+new\n---dash\n\\ No newline at end of file\n";
        let lines = diff_lines(text);
        let kinds: Vec<_> = lines.iter().map(|(k, _)| *k).collect();
        assert_eq!(
            kinds,
            [
                DiffLine::Header,
                DiffLine::Header,
                DiffLine::Header,
                DiffLine::Hunk,
                DiffLine::Context,
                DiffLine::Removed,
                DiffLine::Added,
                DiffLine::Removed,
                DiffLine::Header,
            ]
        );
        assert_eq!(lines[4].1.as_ref(), "    keep  ");
        assert_eq!(diff_lines("").len(), 0);
        assert_eq!(expand_tabs("ab\tc"), "ab  c");
    }

    #[test]
    fn untrack_effect_names_what_the_next_commit_loses() {
        let change = |kind, original: Option<&str>| GitChange {
            path: "new.txt".into(),
            original: original.map(Into::into),
            kind,
            present: true,
        };
        let added = untrack_effect(&change(GitKind::Added, None));
        assert_eq!(
            added,
            untrack_effect(&change(GitKind::Copied, Some("a.txt")))
        );
        assert!(
            added.contains("excluded from the next commit") || added.contains("다음 커밋에서 제외")
        );
        let renamed = untrack_effect(&change(GitKind::Renamed, Some("dir/old.txt")));
        assert!(renamed.contains("dir/old.txt"), "{renamed}");
        let modified = untrack_effect(&change(GitKind::Modified, None));
        assert_ne!(modified, added);
        assert!(!modified.contains("old.txt"));
    }
}
