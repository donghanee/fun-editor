#[cfg(all(test, feature = "gpui-test-support"))]
mod tests;

use super::{Fulgur, Location, model::ExplorerPane, tr};
pub(super) use crate::fulgur::git::GitAction;
use crate::fulgur::{
    editor_tab::TabLocation,
    git::{GitChange, GitKind, GitSnapshot, Request, Response},
    sync::ssh::url::RemoteSpec,
    tab::Tab,
};
use gpui_kit::{
    App, AppContext, Context, Entity, Subscription, Window,
    component::{
        WindowExt,
        input::{InputEvent, InputState},
        notification::NotificationType,
    },
};
use std::path::{Path, PathBuf};

/// A directory in one host's filesystem. A profile is part of the identity:
/// identical paths may be reachable through both writable and read-only connections.
#[derive(Clone)]
struct Target {
    dir: PathBuf,
    remote: Option<RemoteSpec>,
    read_only: bool,
}

fn same_host(a: &RemoteSpec, b: &RemoteSpec) -> bool {
    a.profile_id == b.profile_id && a.host == b.host && a.port == b.port && a.user == b.user
}

impl PartialEq for Target {
    fn eq(&self, other: &Self) -> bool {
        self.dir == other.dir
            && self.read_only == other.read_only
            && match (&self.remote, &other.remote) {
                (None, None) => true,
                (Some(a), Some(b)) => same_host(a, b),
                _ => false,
            }
    }
}

impl Target {
    fn local(path: &Path, read_only: bool) -> Self {
        Self {
            dir: path.to_owned(),
            remote: None,
            read_only,
        }
    }

    fn ssh(mut spec: RemoteSpec, directory: bool, read_only: bool) -> Option<Self> {
        let path = Path::new(&spec.path);
        let dir = if directory { path } else { path.parent()? }.to_owned();
        spec.profile_read_only |= read_only;
        Some(Self {
            dir,
            read_only: spec.profile_read_only,
            remote: Some(spec),
        })
    }

    fn at_root(&self, snapshot: &GitSnapshot) -> Self {
        let mut target = self.clone();
        target.dir.clone_from(&snapshot.root);
        if let Some(spec) = &mut target.remote {
            spec.user.clone_from(&snapshot.remote_user);
        }
        target
    }
}

#[derive(Default)]
pub(super) struct GitState {
    pub(super) snapshot: Option<GitSnapshot>,
    pub(super) busy: bool,
    pub(super) notice: Option<String>,
    pub(super) read_only: bool,
    pub(super) message: Option<Entity<InputState>>,
    subscription: Option<Subscription>,
    message_repo: Option<Target>,
    target: Option<Target>,
    generation: u64,
    visible: bool,
    dirty: bool,
}

impl Fulgur {
    fn git_target(&self, cx: &App) -> Option<Target> {
        let session_locked = Self::shared_state(cx).read_only_session;
        let editor = match self.active_tab(cx) {
            Some(Tab::MarkdownPreview(preview)) => self.editor_tab(preview.source_tab_id, cx),
            _ => self.get_active_editor_tab(cx),
        };
        if let Some(editor) = editor {
            match &editor.location {
                TabLocation::Local(path) => {
                    return Some(Target::local(
                        path.parent()?,
                        session_locked || editor.read_only,
                    ));
                }
                TabLocation::Remote(spec) => {
                    let profile = spec
                        .profile_id
                        .as_ref()
                        .and_then(|id| self.explorer.profiles.get(id));
                    return Target::ssh(
                        spec.clone(),
                        false,
                        session_locked || editor.read_only || profile.is_some_and(|p| p.read_only),
                    );
                }
                _ => {}
            }
        }
        let folder = &self.explorer.selected.as_ref()?.entry;
        if !folder.directory {
            return None;
        }
        match &folder.location {
            Location::Local(p) => Some(Target::local(p, session_locked)),
            Location::Ssh { profile, path } => Target::ssh(
                self.explorer.profiles.get(profile)?.spec(Some(path)).ok()?,
                true,
                session_locked,
            ),
        }
    }

    pub(in crate::fulgur) fn invalidate_git_status(&mut self) {
        self.explorer.git.dirty = true;
    }

    pub(in crate::fulgur) fn sync_git_context(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let visible = self.explorer.pane == ExplorerPane::Git && !self.explorer.collapsed;
        if !visible && !self.explorer.git.visible {
            return;
        }
        let target = if visible { self.git_target(cx) } else { None };
        let git = &mut self.explorer.git;
        if git.visible != visible || git.target != target {
            git.visible = visible;
            git.generation = git.generation.wrapping_add(1);
            git.snapshot = None;
            git.busy = false;
            git.notice = None;
            git.read_only = target.as_ref().is_some_and(|t| t.read_only);
            git.target = target;
            git.dirty = true;
        }
        if visible && git.dirty && !git.busy {
            git.dirty = false;
            if let Some(target) = git.target.clone() {
                self.start_git(target, Request::Status, window, cx);
            }
        }
    }

    pub(super) fn refresh_git(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.explorer.git.notice = None;
        self.invalidate_git_status();
        self.sync_git_context(window, cx);
        cx.notify();
    }

    fn current_repository(&self, cx: &App) -> Option<Target> {
        let git = &self.explorer.git;
        if git.busy || self.git_target(cx) != git.target || self.explorer.pane != ExplorerPane::Git
        {
            return None;
        }
        Some(git.target.as_ref()?.at_root(git.snapshot.as_ref()?))
    }

    pub(super) fn git_action(
        &mut self,
        action: GitAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(target) = self.current_repository(cx).filter(|t| !t.read_only) else {
            return;
        };
        let git = &self.explorer.git;
        let Some(snapshot) = &git.snapshot else {
            return;
        };
        let message = git
            .message
            .as_ref()
            .map_or_else(String::new, |e| e.read(cx).value().to_string());
        if action == GitAction::Commit
            && (message.trim().is_empty()
                || snapshot.changes.is_empty()
                || snapshot.changes.iter().any(|c| c.kind == GitKind::Conflict))
        {
            return;
        }
        let request = Request::Action {
            action,
            branch: snapshot.branch.clone(),
            message,
        };
        self.start_git(target, request, window, cx);
    }

    pub(super) fn git_menu_generation(&self) -> u64 {
        self.explorer.git.generation
    }

    pub(super) fn git_ignore(
        &mut self,
        change: GitChange,
        generation: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.git_menu_generation() != generation || !change.can_ignore() {
            return;
        }
        let Some(target) = self
            .current_repository(cx)
            .filter(|target| !target.read_only)
        else {
            return;
        };
        let Some(snapshot) = self
            .explorer
            .git
            .snapshot
            .as_ref()
            .filter(|s| s.changes.contains(&change))
        else {
            return;
        };
        self.start_git(
            target,
            Request::Ignore {
                change,
                branch: snapshot.branch.clone(),
            },
            window,
            cx,
        );
    }

    pub(super) fn git_diff(
        &mut self,
        change: GitChange,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(target) = self.current_repository(cx) {
            self.start_git(target, Request::Diff(change), window, cx);
        }
    }

    pub(super) fn git_open_original(
        &mut self,
        change: GitChange,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(target) = self.current_repository(cx) else {
            return;
        };
        if !change.present
            || !self
                .explorer
                .git
                .snapshot
                .as_ref()
                .is_some_and(|s| s.changes.contains(&change))
        {
            return;
        }
        if let Some(mut spec) = target.remote {
            let (Some(root), Some(relative)) = (target.dir.to_str(), change.path.to_str()) else {
                return Self::explorer_error(window, cx, tr("Invalid SSH path", "잘못된 SSH 경로"));
            };
            spec.path = format!("{}/{}", root.trim_end_matches('/'), relative);
            self.do_open_remote_file(window, cx, spec);
        } else {
            self.open_local_file(window, cx, target.dir.join(change.path), target.read_only);
        }
    }

    fn start_git(
        &mut self,
        target: Target,
        request: Request,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let git = &mut self.explorer.git;
        let generation = git.generation;
        git.busy = true;
        if !matches!(request, Request::Status) {
            git.notice = None;
        }
        let remote = target.remote.clone();
        let dir = target.dir.clone();
        let work = request.clone();
        let home = git.snapshot.as_ref().and_then(|s| s.remote_home.clone());
        let done = move |this: &mut Self,
                         result: Result<Response, String>,
                         window: &mut Window,
                         cx: &mut Context<Self>| {
            // A pull can change files even when a merge conflicts or a later push fails.
            if matches!(
                request,
                Request::Action {
                    action: GitAction::Pull | GitAction::Sync,
                    ..
                }
            ) {
                this.refresh_pulled_remote_tabs(&target, home.as_deref(), window, cx);
            }
            let current = generation == this.explorer.git.generation && this.explorer.git.visible;
            if !current && request.is_write() {
                let (kind, detail) = match &result {
                    Ok(Response::Done(msg)) => (NotificationType::Info, (*msg).to_string()),
                    Err(err) => (NotificationType::Error, err.clone()),
                    _ => return,
                };
                window.push_notification(
                    (
                        kind,
                        gpui_kit::SharedString::from(format!(
                            "{} · {detail}",
                            target.dir.display()
                        )),
                    ),
                    cx,
                );
                this.invalidate_git_status();
                cx.notify();
            }
            if !current {
                return;
            }
            let git = &mut this.explorer.git;
            git.busy = false;
            match result {
                Ok(Response::Status(snapshot)) => {
                    git.generation = git.generation.wrapping_add(1);
                    let repo = target.at_root(&snapshot);
                    if git.message_repo.as_ref() != Some(&repo) {
                        let input = cx.new(|cx| {
                            InputState::new(window, cx)
                                .placeholder(tr("Commit message", "커밋 메시지"))
                        });
                        git.subscription =
                            Some(cx.subscribe(&input, |_, _, event: &InputEvent, cx| {
                                if matches!(event, InputEvent::Change) {
                                    cx.notify();
                                }
                            }));
                        git.message = Some(input);
                        git.message_repo = Some(repo);
                    }
                    git.snapshot = Some(snapshot);
                }
                Ok(Response::Done(msg)) => {
                    git.notice = Some(msg.into());
                    if let Request::Action {
                        action: GitAction::Commit,
                        message,
                        ..
                    } = &request
                        && let Some(input) = &git.message
                        && input.read(cx).value().as_ref() == message
                    {
                        input.update(cx, |state, cx| state.set_value("", window, cx));
                    }
                }
                Ok(Response::Diff(text)) => {
                    if let Request::Diff(change) = &request {
                        Self::show_git_diff(&change.path, &text, window, cx);
                    }
                }
                Err(err) => {
                    if matches!(request, Request::Status) {
                        git.snapshot = None;
                    }
                    git.notice = Some(err);
                }
            }
            if request.is_write() {
                this.invalidate_git_status();
            }
            cx.notify();
        };
        if let Some(mut spec) = remote {
            spec.path = dir.to_string_lossy().into_owned();
            self.run_remote_git(spec, work, done, window, cx);
        } else {
            let task = cx
                .background_executor()
                .spawn(async move { work.local(&dir).map_err(|e| format!("{e:#}")) });
            cx.spawn_in(window, async move |view, window| {
                let result = task.await;
                let _ = window.update(|window, cx| {
                    view.update(cx, |this, cx| done(this, result, window, cx))
                });
            })
            .detach();
        }
        cx.notify();
    }

    fn refresh_pulled_remote_tabs(
        &mut self,
        target: &Target,
        home: Option<&Path>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(host) = &target.remote else {
            return;
        };
        let tabs = self
            .tabs
            .iter()
            .filter_map(|tab| {
                let editor = tab.read(cx).as_editor()?;
                let TabLocation::Remote(spec) = &editor.location else {
                    return None;
                };
                if editor.modified || editor.awaiting_remote_content || !same_host(host, spec) {
                    return None;
                }
                let path = Path::new(&spec.path);
                let path = if let Ok(tail) = path.strip_prefix("~") {
                    home?.join(tail)
                } else {
                    path.to_owned()
                };
                path.starts_with(&target.dir)
                    .then(|| (editor.id, spec.clone()))
            })
            .collect::<Vec<_>>();
        for (id, spec) in tabs {
            self.open_remote_file_with_target(
                window,
                cx,
                spec,
                Some(id),
                false,
                super::OpenRequest::default(),
            );
        }
    }
}
