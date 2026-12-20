use super::{
    Entry, Explorer, Favorite, Fulgur, Location, Profile,
    model::{TreeRoot, TreeRow},
    ssh_config_picker::ConfigHostPicker,
    tr,
};
use crate::fulgur::sync::ssh::session::SshConfigHosts;
use gpui_kit::component::{
    WindowExt,
    checkbox::Checkbox,
    dialog::DialogButtonProps,
    input::{Input, InputState},
};
use gpui_kit::{
    AppContext, Context, Entity, Focusable, InteractiveElement, ParentElement, Styled, Window, div,
};
use std::{
    cell::Cell,
    path::{Component, Path, PathBuf},
    rc::Rc,
};

// The GPUI test platform does not implement reveal_path or open_with_system.
#[cfg(all(test, feature = "gpui-test-support"))]
#[derive(Default)]
pub(super) struct FileManagerRequest(pub Cell<Option<PathBuf>>);
#[cfg(all(test, feature = "gpui-test-support"))]
impl gpui_kit::Global for FileManagerRequest {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Action {
    Open,
    Refresh,
    Favorite,
    OpenFolderLocation,
    Copy,
    File,
    Directory,
    Rename,
    Trash,
    Remove,
    DeleteRemoteFolder,
    AddWritableConnection,
    GoToSshParent,
    RenameSshConnection,
    RenameFavoriteFolder,
}

impl Explorer {
    pub(super) fn entry_actions(&self, e: &Entry) -> Vec<(Action, &'static str)> {
        let mut a = vec![
            (Action::Open, tr("Open", "열기")),
            (Action::Favorite, tr("Toggle favorite", "즐겨찾기 전환")),
        ];
        if matches!(e.location, Location::Local(_)) {
            a.push((
                Action::OpenFolderLocation,
                tr("Open folder location", "폴더 위치 열기"),
            ));
        }
        a.push((
            Action::Copy,
            if e.directory {
                tr("Copy folder path", "폴더 경로 복사")
            } else {
                tr("Copy file path", "파일 경로 복사")
            },
        ));
        if e.directory {
            a.push((Action::Refresh, tr("Refresh folder", "폴더 새로고침")));
        }
        if matches!(e.location, Location::Local(_)) {
            if e.directory {
                a.extend([
                    (Action::File, tr("New file…", "새 파일…")),
                    (Action::Directory, tr("New folder…", "새 폴더…")),
                ]);
            }
            #[cfg(target_os = "macos")]
            a.extend([
                (Action::Rename, tr("Rename…", "이름 변경…")),
                (Action::Trash, tr("Move to Trash…", "휴지통으로 이동…")),
            ]);
        }
        let ssh_folder = match &e.location {
            Location::Ssh { profile, .. } if e.directory => self.profiles.get(profile),
            _ => None,
        };
        if ssh_folder.is_some_and(|profile| profile.read_only) {
            a.push((
                Action::AddWritableConnection,
                tr("Add writable SSH connection…", "쓰기 가능한 SSH 연결 추가…"),
            ));
        }
        if self.roots.contains(&e.location) {
            let title = match e.location {
                Location::Local(_) => tr("Remove root", "루트 제거"),
                Location::Ssh { .. } => tr("Delete saved SSH connection…", "저장된 SSH 연결 삭제…"),
            };
            a.push((Action::Remove, title));
        } else if let Some(profile) = ssh_folder {
            a.push((
                Action::DeleteRemoteFolder,
                if profile.read_only {
                    tr(
                        "Delete folder from server (read-only)",
                        "서버에서 폴더 삭제 (읽기 전용)",
                    )
                } else {
                    tr("Delete folder from server…", "서버에서 폴더 삭제…")
                },
            ));
        }
        a
    }

    /// Extra actions for a saved SSH connection's workspace root row.
    ///
    /// Favorite copies of a root are excluded by the caller, since navigating would move
    /// the connection rather than the favorite.
    pub(super) fn ssh_root_actions(&self, e: &Entry) -> Vec<(Action, &'static str)> {
        let Location::Ssh { profile, .. } = &e.location else {
            return Vec::new();
        };
        if !self.roots.contains(&e.location) || !self.profiles.contains_key(profile) {
            return Vec::new();
        }
        let mut a = Vec::new();
        if self.can_go_to_ssh_parent(&e.location) {
            a.push((
                Action::GoToSshParent,
                tr("Go to parent folder", "상위 폴더로 이동"),
            ));
        }
        a.push((
            Action::RenameSshConnection,
            tr("Rename SSH connection…", "SSH 연결 이름 변경…"),
        ));
        a
    }

    /// Display-name action for a favorite folder's own top-level row.
    ///
    /// Files, workspace rows and rows inside a favorite keep only their usual actions.
    pub(super) fn favorite_folder_actions(&self, row: &TreeRow) -> Vec<(Action, &'static str)> {
        let favorite_folder = row.depth == 0
            && row.entry.directory
            && matches!(row.root.as_ref(), TreeRoot::Favorite(key) if *key == row.entry.location)
            && self
                .favorites
                .iter()
                .any(|f| f.directory && f.location == row.entry.location);
        if !favorite_folder {
            return Vec::new();
        }
        vec![(
            Action::RenameFavoriteFolder,
            tr("Rename favorite folder…", "즐겨찾기 폴더 이름 변경…"),
        )]
    }
}
impl Fulgur {
    pub(super) fn entry_action(
        &mut self,
        action: Action,
        e: Entry,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.explorer.tree_rows = None;
        match action {
            Action::Open => self.activate_entry(&e, window, cx),
            Action::Refresh => self.expand_folder(e.location, window, cx),
            Action::OpenFolderLocation => {
                let Location::Local(path) = e.location else {
                    return;
                };
                #[cfg(all(test, feature = "gpui-test-support"))]
                if let Some(request) = cx.try_global::<FileManagerRequest>() {
                    request.0.set(Some(path));
                    return;
                }
                // A filesystem root has no enclosing folder to reveal it in.
                if path.parent().is_none() && e.directory {
                    cx.open_with_system(&path);
                } else {
                    cx.reveal_path(&path);
                }
            }
            Action::Copy => {
                let path = match &e.location {
                    Location::Local(p) => p.display().to_string(),
                    Location::Ssh { profile, path } => self
                        .explorer
                        .profiles
                        .get(profile)
                        .and_then(|p| p.spec(Some(path)).ok())
                        .map_or_else(|| path.clone(), |s| super::format_remote_url(&s)),
                };
                cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(path));
            }
            Action::Favorite => {
                let old = self
                    .explorer
                    .favorites
                    .iter()
                    .position(|f| f.location == e.location);
                // Removal goes by location, since the stored name can differ from the
                // label shown for a renamed favorite or connection root.
                if let Some(i) = old {
                    let removed = self.explorer.favorites.remove(i);
                    self.remove_workspace_favorite(&removed.location, window, cx);
                } else {
                    let favorite = Favorite::from(e);
                    self.store_workspace_item("favorite", &favorite, true, window, cx);
                    self.explorer.favorites.push(favorite);
                }
                cx.notify();
            }
            Action::Remove => {
                if !self.explorer.roots.contains(&e.location) {
                    return;
                }
                match &e.location {
                    Location::Local(path) => {
                        self.explorer.roots.retain(|root| root != &e.location);
                        self.forget_subtree(&e.location);
                        self.store_workspace_item("local", path, false, window, cx);
                        cx.notify();
                    }
                    Location::Ssh { profile, .. } => {
                        let id = profile.clone();
                        cx.defer_in(window, move |this, w, cx| {
                            this.confirm_remove_ssh_connection(&id, w, cx);
                        });
                    }
                }
            }
            Action::AddWritableConnection => {
                let Location::Ssh { profile, .. } = e.location else {
                    return;
                };
                cx.defer_in(window, move |this, w, cx| {
                    if let Some(p) = this.explorer.profiles.get(&profile).filter(|p| p.read_only) {
                        let name = format!("{} ({})", p.alias, tr("writable", "쓰기 가능"));
                        Self::profile_form(name, p.url.clone(), Some(p), w, cx);
                    }
                });
            }
            Action::DeleteRemoteFolder => cx.defer_in(window, move |this, window, cx| {
                this.confirm_remote_folder_deletion(e, window, cx);
            }),
            Action::GoToSshParent => {
                if self.explorer.can_go_to_ssh_parent(&e.location) {
                    self.go_to_ssh_parent(e.location, window, cx);
                }
            }
            Action::RenameSshConnection => {
                let Location::Ssh { profile, .. } = e.location else {
                    return;
                };
                cx.defer_in(window, move |this, w, cx| {
                    this.rename_ssh_connection_dialog(profile, w, cx);
                });
            }
            Action::RenameFavoriteFolder => {
                let favorite = e.directory
                    && self
                        .explorer
                        .favorites
                        .iter()
                        .any(|f| f.directory && f.location == e.location);
                if !favorite {
                    return;
                }
                cx.defer_in(window, move |_, w, cx| {
                    let location = e.location;
                    Self::name_dialog(
                        NameDialog {
                            title: tr("Rename favorite folder", "즐겨찾기 폴더 이름 변경"),
                            placeholder: tr("Folder name", "폴더 이름"),
                            selector: "rename-favorite-folder",
                            current: e.name,
                        },
                        move |this, name, w, cx| {
                            this.rename_favorite_folder(&location, name, w, cx)
                        },
                        w,
                        cx,
                    );
                });
            }
            Action::File | Action::Directory | Action::Rename | Action::Trash => {
                let Location::Local(path) = e.location else {
                    return;
                };
                if matches!(action, Action::Trash) {
                    let owner = cx.entity();
                    let name = e.name;
                    window.open_alert_dialog(cx, move |dialog, _, _| {
                        let path = path.clone();
                        let owner = owner.clone();
                        dialog
                            .title(tr("Move to Trash?", "휴지통으로 이동할까요?"))
                            .child(name.clone())
                            .button_props(
                                DialogButtonProps::default()
                                    .show_cancel(true)
                                    .ok_text(tr("Move to Trash", "휴지통으로 이동"))
                                    .cancel_text(tr("Cancel", "취소")),
                            )
                            .on_ok(move |_, w, cx| {
                                owner.update(cx, |_, cx| {
                                    Self::edit_local(action, path.clone(), None, w, cx);
                                });
                                true
                            })
                    });
                    return;
                }
                let title = match action {
                    Action::File => tr("New file", "새 파일"),
                    Action::Directory => tr("New folder", "새 폴더"),
                    _ => tr("Rename", "이름 변경"),
                };
                let initial = if matches!(action, Action::Rename) {
                    e.name
                } else {
                    String::new()
                };
                let input = cx.new(|cx| InputState::new(window, cx));
                input.update(cx, |s, cx| s.set_value(initial, window, cx));
                let owner = cx.entity();
                window.open_alert_dialog(cx, move |dialog, w, cx| {
                    let input = input.clone();
                    let owner = owner.clone();
                    let path = path.clone();
                    if !input.read(cx).focus_handle(cx).is_focused(w) {
                        w.focus(&input.read(cx).focus_handle(cx), cx);
                    }
                    dialog
                        .title(title)
                        .child(Input::new(&input))
                        .keyboard(true)
                        .button_props(
                            DialogButtonProps::default()
                                .show_cancel(true)
                                .ok_text(title)
                                .cancel_text(tr("Cancel", "취소")),
                        )
                        .on_ok(move |_, w, cx| {
                            let name = input.read(cx).value().to_string();
                            if !valid_name(&name) {
                                Self::explorer_error(
                                    w,
                                    cx,
                                    tr("Enter one file name.", "파일 이름 하나를 입력하세요."),
                                );
                                return false;
                            }
                            owner.update(cx, |_, cx| {
                                Self::edit_local(action, path.clone(), Some(name), w, cx);
                            });
                            true
                        })
                });
            }
        }
    }

    fn edit_local(
        action: Action,
        path: PathBuf,
        name: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let parent = if matches!(action, Action::File | Action::Directory) {
            path.clone()
        } else {
            path.parent().unwrap_or(&path).to_owned()
        };
        let task = cx.background_executor().spawn(async move {
            let target = parent.join(name.unwrap_or_default());
            match action {
                Action::File => {
                    std::fs::OpenOptions::new()
                        .write(true)
                        .create_new(true)
                        .open(&target)?;
                }
                Action::Directory => std::fs::create_dir(&target)?,
                #[cfg(target_os = "macos")]
                Action::Rename | Action::Trash => {
                    use objc2_foundation::{NSFileManager, NSURL};
                    let src = NSURL::from_file_path(&path)
                        .ok_or_else(|| anyhow::anyhow!("Invalid path"))?;
                    let manager = NSFileManager::defaultManager();
                    if matches!(action, Action::Trash) {
                        manager.trashItemAtURL_resultingItemURL_error(&src, None)
                    } else {
                        let dst = NSURL::from_file_path(&target)
                            .ok_or_else(|| anyhow::anyhow!("Invalid name"))?;
                        manager.moveItemAtURL_toURL_error(&src, &dst)
                    }
                    .map_err(|e| anyhow::anyhow!("{e}"))?;
                }
                _ => anyhow::bail!("Unsupported operation"),
            }
            anyhow::Ok((parent, target, path))
        });
        cx.spawn_in(window, async move |view, window| {
            let outcome = task.await;
            window.update(|window, cx| {
                view.update(cx, |this, cx| match outcome {
                    Err(e) => Self::explorer_error(window, cx, e),
                    Ok((parent, target, old)) => {
                        let parent = Location::Local(parent);
                        if this.explorer.expanded.contains(&parent) {
                            this.expand_folder(parent, window, cx);
                        }
                        if matches!(action, Action::Trash | Action::Rename) {
                            let key = Location::Local(old.clone());
                            this.forget_subtree(&key);
                            if this.explorer.roots.contains(&key) {
                                this.explorer.roots.retain(|r| r != &key);
                                this.store_workspace_item("local", &old, false, window, cx);
                                if matches!(action, Action::Rename) {
                                    this.add_local_root(target.clone(), window, cx);
                                }
                            }
                            cx.notify();
                        }
                        if matches!(action, Action::File) {
                            this.do_open_file(window, cx, target);
                        } else if matches!(action, Action::Rename) {
                            let tabs: Vec<_> = this
                                .tabs
                                .iter()
                                .filter_map(|tab| {
                                    let e = tab.read(cx).as_editor()?;
                                    let tail = e.file_path()?.strip_prefix(&old).ok()?;
                                    Some((
                                        e.id,
                                        if tail.as_os_str().is_empty() {
                                            target.clone()
                                        } else {
                                            target.join(tail)
                                        },
                                    ))
                                })
                                .collect();
                            for (id, path) in tabs {
                                this.retarget_tab_to_saved_file(id, &path, cx);
                            }
                        }
                    }
                })
            })??;
            anyhow::Ok(())
        })
        .detach();
    }

    /// Prefilled name dialog for a saved SSH connection; OK keeps it open on rejection.
    fn rename_ssh_connection_dialog(
        &mut self,
        profile: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(current) = self
            .explorer
            .profiles
            .get(&profile)
            .map(|p| p.alias.clone())
        else {
            return;
        };
        Self::name_dialog(
            NameDialog {
                title: tr("Rename SSH connection", "SSH 연결 이름 변경"),
                placeholder: tr("Connection name", "연결 이름"),
                selector: "rename-ssh-connection",
                current,
            },
            move |this, name, w, cx| this.rename_ssh_connection(&profile, name, w, cx),
            window,
            cx,
        );
    }

    /// Prefilled single-name dialog. `submit` gets the trimmed name; `false` keeps it open.
    fn name_dialog(
        spec: NameDialog,
        submit: impl Fn(&mut Self, &str, &mut Window, &mut Context<Self>) -> bool + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let NameDialog {
            title,
            placeholder,
            selector,
            current,
        } = spec;
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(placeholder)
                .default_value(current)
        });
        let owner = cx.entity();
        let submit = Rc::new(submit);
        let focused = Rc::new(Cell::new(false));
        window.open_alert_dialog(cx, move |dialog, w, cx| {
            if !focused.replace(true) {
                w.focus(&input.read(cx).focus_handle(cx), cx);
            }
            let input = input.clone();
            let owner = owner.clone();
            let submit = Rc::clone(&submit);
            dialog
                .title(title)
                .child(
                    div()
                        .debug_selector(move || selector.into())
                        .child(Input::new(&input)),
                )
                .keyboard(true)
                .button_props(
                    DialogButtonProps::default()
                        .show_cancel(true)
                        .ok_text(tr("Rename", "이름 변경"))
                        .cancel_text(tr("Cancel", "취소")),
                )
                .on_ok(move |_, w, cx| {
                    let name = input.read(cx).value().trim().to_owned();
                    owner.update(cx, |this, cx| submit(this, &name, w, cx))
                })
        });
    }

    pub(super) fn new_profile(window: &mut Window, cx: &mut Context<Self>) {
        let hosts = cx
            .background_executor()
            .spawn(async { SshConfigHosts::load() });
        ConfigHostPicker::open(hosts, window, cx);
    }

    /// Replace the chooser with a draft for the selected alias or a blank manual profile.
    pub(super) fn show_profile_form(
        host: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.close_dialog(cx);
        Self::profile_form(
            host.unwrap_or_default().to_owned(),
            host.map_or_else(String::new, |host| format!("ssh://{host}/~/")),
            None,
            window,
            cx,
        );
    }

    fn profile_form(
        name: String,
        address: String,
        copy_from: Option<&Profile>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let focus_address = !name.is_empty();
        let writable_copy = copy_from.is_some();
        let alias = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(tr("Profile name", "프로필 이름"))
                .default_value(name)
        });
        let url = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("ssh://user@host:22/~/")
                .default_value(address)
        });
        let initial_focus = if focus_address { &url } else { &alias }
            .read(cx)
            .focus_handle(cx);
        let identity = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(tr(
                    "Private key path (optional)",
                    "개인 키 절대 경로 (선택)",
                ))
                .default_value(
                    copy_from
                        .and_then(|p| p.identity.as_deref())
                        .and_then(Path::to_str)
                        .unwrap_or_default()
                        .to_owned(),
                )
        });
        let remember = Rc::new(Cell::new(false));
        let read_only = Rc::new(Cell::new(!writable_copy));
        let owner = cx.entity();
        let focused = Rc::new(Cell::new(false));
        window.open_alert_dialog(cx, move |dialog, w, cx| {
            if !focused.replace(true) {
                w.focus(&initial_focus, cx);
            }
            let alias = alias.clone();
            let url = url.clone();
            let identity = identity.clone();
            let remember = remember.clone();
            let remember_toggle = remember.clone();
            let checked = read_only.clone();
            let toggle = checked.clone();
            let owner = owner.clone();
            dialog
                .title(if writable_copy {
                    tr("Add writable SSH connection", "쓰기 가능한 SSH 연결 추가")
                } else {
                    tr("Add SSH profile", "SSH 프로필 추가")
                })
                .children(writable_copy.then(|| {
                    tr(
                        "This adds a separate connection for editing and deleting server files.",
                        "서버의 파일과 폴더를 수정하거나 삭제할 수 있는 연결을 별도로 추가합니다.",
                    )
                }))
                .keyboard(true)
                .button_props(
                    DialogButtonProps::default()
                        .show_cancel(true)
                        .ok_text(tr("Add", "추가"))
                        .cancel_text(tr("Cancel", "취소")),
                )
                .child(Input::new(&alias))
                .child(Input::new(&url))
                .child(Input::new(&identity))
                .child(
                    Checkbox::new("ssh-keychain")
                        .label(tr(
                            "Remember credentials in Keychain",
                            "키체인에 인증 정보 저장",
                        ))
                        .checked(remember.get())
                        .on_click(move |v, w, _| {
                            remember_toggle.set(*v);
                            w.refresh();
                        }),
                )
                .child(
                    Checkbox::new("profile-read-only")
                        .label(tr("Read only", "읽기 전용"))
                        .checked(checked.get())
                        .on_click(move |val, w, _| {
                            toggle.set(*val);
                            w.refresh();
                        }),
                )
                .on_ok(move |_, w, cx| {
                    match Profile::new(
                        alias.read(cx).value().to_string(),
                        url.read(cx).value().as_ref(),
                        checked.get(),
                    ) {
                        Ok(mut p) => {
                            p.remember = remember.get();
                            let path = PathBuf::from(identity.read(cx).value().as_ref());
                            if !path.as_os_str().is_empty() {
                                if !path.is_absolute() || !path.is_file() {
                                    Self::explorer_error(
                                        w,
                                        cx,
                                        tr(
                                            "Choose an existing key by absolute path.",
                                            "개인 키 파일의 절대 경로를 입력하세요.",
                                        ),
                                    );
                                    return false;
                                }
                                p.identity = Some(path);
                            }
                            owner.update(cx, |this, cx| {
                                let root = match this.install_profile(p.clone()) {
                                    Ok(root) => root,
                                    Err(e) => {
                                        Self::explorer_error(w, cx, e);
                                        return;
                                    }
                                };
                                this.explorer.set_pane(super::model::ExplorerPane::Ssh);
                                this.explorer.selected = Some(this.explorer.workspace_row(&root));
                                this.store_workspace_item("ssh", &p, true, w, cx);
                                cx.notify();
                            });
                            true
                        }
                        Err(e) => {
                            Self::explorer_error(w, cx, e);
                            false
                        }
                    }
                })
        });
    }

    pub(in crate::fulgur) fn quick_open(&self, window: &mut Window, cx: &mut Context<Self>) {
        let mut entries: Vec<_> = self
            .explorer
            .cached
            .values()
            .flatten()
            .filter(|e| !e.directory)
            .cloned()
            .collect();
        entries.extend(
            self.explorer
                .favorites
                .iter()
                .filter(|f| !f.directory)
                .map(Favorite::entry),
        );
        for path in self.settings.get_recent_files() {
            if path.is_absolute() {
                entries.push(Entry {
                    name: path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                    location: Location::Local(path),
                    directory: false,
                });
            }
        }
        entries.sort_by(|a, b| a.name.cmp(&b.name));
        let mut seen = std::collections::HashSet::new();
        entries.retain(|e| seen.insert(e.location.clone()));
        let owner = cx.entity();
        let chooser = cx.new(|cx| Chooser::new(entries, owner, window, cx));
        window.focus(&chooser.read(cx).input.read(cx).focus_handle(cx), cx);
        window.open_alert_dialog(cx, move |dialog, _, _| {
            let chooser = chooser.clone();
            dialog
                .title(tr("Quick Open", "빠른 열기"))
                .keyboard(true)
                .child(chooser.clone())
                .button_props(
                    DialogButtonProps::default()
                        .ok_text(tr("Open", "열기"))
                        .cancel_text(tr("Cancel", "취소"))
                        .show_cancel(true),
                )
                .on_ok(move |_, w, cx| chooser.update(cx, |s, cx| s.open_first(w, cx)))
        });
    }
}

/// Text and test selector of a `name_dialog`.
struct NameDialog {
    title: &'static str,
    placeholder: &'static str,
    selector: &'static str,
    current: String,
}

fn valid_name(s: &str) -> bool {
    !s.contains(['/', '\0'])
        && matches!(
            Path::new(s).components().collect::<Vec<_>>().as_slice(),
            [Component::Normal(_)]
        )
        && s != "."
        && s != ".."
}

struct Chooser {
    entries: Vec<Entry>,
    input: Entity<InputState>,
    owner: Entity<Fulgur>,
    _watch: gpui_kit::Subscription,
}
impl Chooser {
    fn new(
        entries: Vec<Entry>,
        owner: Entity<Fulgur>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx));
        let watch = cx.observe(&input, |_, _, cx| cx.notify());
        Self {
            entries,
            input,
            owner,
            _watch: watch,
        }
    }
    fn matches(&self, cx: &gpui_kit::App) -> Vec<&Entry> {
        let q = self.input.read(cx).value().to_lowercase();
        self.entries
            .iter()
            .filter(|e| entry_label(e).to_lowercase().contains(&q))
            .take(30)
            .collect()
    }
    fn open_first(&self, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if let Some(e) = self.matches(cx).first().copied().cloned() {
            self.owner
                .update(cx, |app, cx| app.activate_entry(&e, w, cx));
            true
        } else {
            false
        }
    }
}
fn entry_label(e: &Entry) -> String {
    match &e.location {
        Location::Local(p) => p.display().to_string(),
        Location::Ssh { path, .. } => path.clone(),
    }
}
impl gpui_kit::Render for Chooser {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl gpui_kit::IntoElement {
        use gpui_kit::component::scroll::ScrollableElement;
        use gpui_kit::{InteractiveElement, StatefulInteractiveElement};
        let mut list = div()
            .id("quick-results")
            .max_h(gpui_kit::px(300.))
            .overflow_y_scrollbar();
        for (i, e) in self.matches(cx).into_iter().enumerate() {
            let owner = self.owner.clone();
            let entry = e.clone();
            list = list.child(
                div()
                    .id(("quick", i))
                    .p_1()
                    .text_sm()
                    .cursor_pointer()
                    .child(entry_label(e))
                    .on_click(move |_, w, cx| {
                        w.close_dialog(cx);
                        owner.update(cx, |app, cx| app.activate_entry(&entry, w, cx));
                    }),
            );
        }
        div().child(Input::new(&self.input)).child(list)
    }
}

#[cfg(all(test, feature = "gpui-test-support"))]
mod ssh_profile_tests {
    use super::*;
    use crate::{
        fulgur::ui::menus::build_default_key_bindings, test_support::setup_fulgur_with_root,
    };
    use gpui_kit::{Modifiers, Task, TestAppContext, VisualTestContext};

    fn draw(cx: &mut VisualTestContext) {
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }

    #[gpui_kit::test]
    fn config_host_selection_edits_the_draft_until_add(cx: &mut TestAppContext) {
        let (app, mut view) = setup_fulgur_with_root(cx);
        view.update(|window, cx| {
            cx.bind_keys(build_default_key_bindings());
            let hosts =
                SshConfigHosts::parse("Host alpha\nHost work\n HostName localhost\n Port 2222\n");
            app.update(cx, |_, cx| {
                ConfigHostPicker::open(Task::ready(Ok(hosts)), window, cx);
            });
        });
        draw(&mut view);
        assert!(view.debug_bounds("ssh-host-row-0").is_some());
        assert!(view.debug_bounds("ssh-host-row-1").is_some());
        assert!(view.debug_bounds("manual-ssh-profile").is_some());
        view.simulate_input("work");
        draw(&mut view);
        view.simulate_keystrokes("enter");
        draw(&mut view);
        view.update(|window, cx| {
            assert!(window.has_active_dialog(cx));
            assert!(app.read(cx).explorer.profiles.is_empty());
        });
        view.simulate_keystrokes("secondary-right");
        view.simulate_input("notes");
        view.simulate_keystrokes("enter");
        draw(&mut view);
        view.update(|window, cx| {
            assert!(!window.has_active_dialog(cx));
            let explorer = &app.read(cx).explorer;
            assert_eq!(explorer.profiles.len(), 1);
            let profile = explorer.profiles.values().next().unwrap();
            let spec = profile.spec(None).unwrap();
            assert_eq!(profile.alias, "work");
            assert_eq!(spec.host, "work");
            assert_eq!(spec.path, "~/notes");
            assert!(profile.read_only);
            assert!(!profile.remember);
        });
    }

    #[gpui_kit::test]
    fn clicking_a_visible_host_opens_a_draft_that_can_be_cancelled(cx: &mut TestAppContext) {
        let (app, mut view) = setup_fulgur_with_root(cx);
        view.update(|window, cx| {
            let hosts = SshConfigHosts::parse("Host alpha beta");
            app.update(cx, |_, cx| {
                ConfigHostPicker::open(Task::ready(Ok(hosts)), window, cx);
            });
        });
        draw(&mut view);
        let row = view
            .debug_bounds("ssh-host-row-1")
            .expect("second saved host");
        view.simulate_click(row.center(), Modifiers::none());
        draw(&mut view);
        assert!(view.debug_bounds("manual-ssh-profile").is_none());
        view.update(|window, cx| assert!(window.has_active_dialog(cx)));
        view.simulate_keystrokes("escape");
        draw(&mut view);
        view.update(|window, cx| {
            assert!(!window.has_active_dialog(cx));
            assert!(app.read(cx).explorer.profiles.is_empty());
        });
    }

    #[gpui_kit::test]
    fn manual_profile_is_available_without_config_hosts(cx: &mut TestAppContext) {
        let (app, mut view) = setup_fulgur_with_root(cx);
        view.update(|window, cx| {
            cx.bind_keys(build_default_key_bindings());
            app.update(cx, |_, cx| {
                ConfigHostPicker::open(Task::ready(Ok(SshConfigHosts::default())), window, cx);
            });
        });
        draw(&mut view);
        assert!(view.debug_bounds("ssh-host-row-0").is_none());
        let manual = view
            .debug_bounds("manual-ssh-profile")
            .expect("manual add button");
        view.simulate_click(manual.center(), Modifiers::none());
        draw(&mut view);
        view.simulate_input("Manual");
        view.simulate_keystrokes("tab");
        view.simulate_input("localhost");
        view.simulate_keystrokes("enter");
        draw(&mut view);
        view.update(|_, cx| {
            let explorer = &app.read(cx).explorer;
            assert_eq!(explorer.profiles.len(), 1);
            let profile = explorer.profiles.values().next().unwrap();
            assert_eq!(profile.alias, "Manual");
            assert_eq!(profile.spec(None).unwrap().host, "localhost");
        });
    }
}
