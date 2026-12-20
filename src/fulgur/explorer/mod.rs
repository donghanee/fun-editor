//! Persistent local and SSH roots. Listing and persistence run off the GPUI thread.
mod dialogs;
mod favorites;
mod file_open;
pub(in crate::fulgur) use file_open::{OpenMode, OpenRequest};
mod git_panel;
mod git_view;
mod icons;
mod local_shell;
mod model;
mod remote_folder;
mod shell;
mod ssh_config_picker;
mod ssh_connection;
mod store;
mod view;
mod watch;
use crate::fulgur::{
    Fulgur,
    i18n::tr,
    sync::ssh::{sftp::RemoteDirectoryEntry, url::format_remote_url},
};
use favorites::Favorite;
use gpui_kit::component::{WindowExt, notification::NotificationType};
use gpui_kit::{Context, PathPromptOptions, Window};
pub(in crate::fulgur) use model::Explorer;
use model::{Entry, Location, Profile};
use serde::Serialize;
use std::path::PathBuf;

impl Fulgur {
    pub(in crate::fulgur) fn remote_workspace_root(
        &self,
        spec: &crate::fulgur::sync::ssh::url::RemoteSpec,
    ) -> Option<String> {
        self.explorer
            .profiles
            .get(spec.profile_id.as_deref()?)?
            .spec(None)
            .ok()
            .map(|s| s.path)
    }

    pub(in crate::fulgur) fn workspace_boundary(&self, dir: &std::path::Path) -> PathBuf {
        self.explorer
            .roots
            .iter()
            .filter_map(|r| match r {
                Location::Local(path) if dir.starts_with(path) => Some(path),
                _ => None,
            })
            .max_by_key(|p| p.components().count())
            .cloned()
            .unwrap_or_else(|| dir.to_owned())
    }

    pub(super) fn initialize_explorer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.explorer.initialized {
            return;
        }
        self.explorer.initialized = true;
        if cfg!(test) {
            return;
        }
        self.start_tree_watch(window, cx);
        let store = store::WorkspaceStore::start();
        let rx = store.load();
        self.explorer.store = Some(store);
        cx.spawn_in(window, async move |view, window| {
            let result = rx.await?;
            window.update(|window, cx| {
                view.update(cx, |this, cx| {
                    match result.and_then(|rows| {
                        for (kind, item) in rows {
                            this.restore_workspace_item(&kind, &item)?;
                        }
                        Ok(())
                    }) {
                        Ok(()) => cx.notify(),
                        Err(e) => Self::explorer_error(window, cx, e),
                    }
                })
            })??;
            anyhow::Ok(())
        })
        .detach();
    }

    fn restore_workspace_item(&mut self, kind: &str, item: &str) -> anyhow::Result<()> {
        self.explorer.tree_rows = None;
        match kind {
            "local" => {
                let path = serde_json::from_str::<PathBuf>(item)?;
                #[cfg(all(target_os = "macos", feature = "mac-app-store"))]
                crate::fulgur::utils::sandbox::restore(&path);
                let loc = Location::Local(path);
                if !self.explorer.roots.contains(&loc) {
                    self.explorer.roots.push(loc);
                }
            }
            "ssh" => {
                self.install_profile(serde_json::from_str(item)?)?;
            }
            "favorite" => {
                let f: Favorite = serde_json::from_str(item)?;
                #[cfg(all(target_os = "macos", feature = "mac-app-store"))]
                if let Location::Local(path) = &f.location {
                    crate::fulgur::utils::sandbox::restore(path);
                }
                if !self
                    .explorer
                    .favorites
                    .iter()
                    .any(|e| e.location == f.location)
                {
                    self.explorer.favorites.push(f);
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn install_profile(&mut self, p: Profile) -> anyhow::Result<Location> {
        self.explorer.tree_rows = None;
        let spec = p.spec(None)?;
        let key = Location::Ssh {
            profile: p.id.clone(),
            path: spec.path,
        };
        if !self.explorer.roots.contains(&key) {
            self.explorer.roots.push(key.clone());
        }
        self.explorer.profiles.insert(p.id.clone(), p);
        Ok(key)
    }

    fn store_workspace_item(
        &self,
        kind: &str,
        item: &impl Serialize,
        add: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(store) = &self.explorer.store else {
            return;
        };
        let value = match serde_json::to_string(item) {
            Ok(s) => s,
            Err(e) => {
                Self::explorer_error(window, cx, e);
                return;
            }
        };
        Self::report_workspace_store_error(store.change(kind, value, add), window, cx);
    }

    fn report_workspace_store_error(
        rx: futures::channel::oneshot::Receiver<anyhow::Result<()>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.spawn_in(window, async move |_, window| {
            if let Err(e) = rx
                .await
                .map_err(anyhow::Error::from)
                .and_then(|result| result)
            {
                window.update(|window, cx| Self::explorer_error(window, cx, e))?;
            }
            anyhow::Ok(())
        })
        .detach();
    }

    fn explorer_error(window: &mut Window, cx: &mut gpui_kit::App, e: impl std::fmt::Display) {
        window.push_notification(
            (
                NotificationType::Error,
                gpui_kit::SharedString::from(e.to_string()),
            ),
            cx,
        );
    }

    pub(super) fn add_workspace_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.explorer.collapsed = false;
        cx.notify();
        let choose = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: true,
            prompt: None,
        });
        cx.spawn_in(window, async move |view, window| {
            if let Some(paths) = choose.await?? {
                window.update(|window, cx| {
                    view.update(cx, |this, cx| {
                        for path in paths {
                            this.add_local_root(path, window, cx);
                        }
                    })
                })??;
            }
            anyhow::Ok(())
        })
        .detach();
    }

    pub(in crate::fulgur) fn add_local_root(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.explorer.set_pane(model::ExplorerPane::Files);
        self.explorer.collapsed = false;
        #[cfg(all(target_os = "macos", feature = "mac-app-store"))]
        crate::fulgur::utils::sandbox::remember(&path);
        let key = Location::Local(path.canonicalize().unwrap_or(path));
        if !self.explorer.roots.contains(&key) {
            self.explorer.roots.push(key.clone());
            if let Location::Local(path) = &key {
                self.store_workspace_item("local", path, true, window, cx);
            }
        }
        self.explorer.selected = Some(self.explorer.workspace_row(&key));
        self.expand_folder(key, window, cx);
    }

    pub(super) fn toggle_explorer(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.explorer.collapsed = !self.explorer.collapsed;
        cx.notify();
    }

    fn activate_entry(&mut self, entry: &Entry, window: &mut Window, cx: &mut Context<Self>) {
        self.open_entry(entry, OpenMode::Keep, window, cx);
    }

    fn open_entry(
        &mut self,
        entry: &Entry,
        mode: OpenMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let key = &entry.location;
        if entry.directory {
            self.explorer.supersede_file_open();
            self.explorer.tree_rows = None;
            if self.explorer.expanded.remove(key) {
                self.forget_subtree(key);
                cx.notify();
            } else {
                self.expand_folder(key.clone(), window, cx);
            }
        } else if let Some(request) = self.explorer.request_file(key, mode) {
            match key {
                Location::Local(path) => {
                    let path = path.clone();
                    let resolve = cx
                        .background_executor()
                        .spawn(async move { std::fs::canonicalize(&path).unwrap_or(path) });
                    cx.spawn_in(window, async move |view, window| {
                        let path = resolve.await;
                        if request.is_pending() {
                            window
                                .update(|w, cx| {
                                    view.update(cx, |app, cx| {
                                        app.open_local_file_with_request(
                                            w, cx, path, false, request,
                                        );
                                    })
                                })
                                .ok();
                        }
                    })
                    .detach();
                }
                Location::Ssh { profile, path } => {
                    if let Some(profile) = self.explorer.profiles.get(profile) {
                        match profile.spec(Some(path)) {
                            Ok(spec) => {
                                self.open_remote_file_in_new_tab(window, cx, spec, false, request);
                            }
                            Err(e) => Self::explorer_error(window, cx, e),
                        }
                    }
                }
            }
        }
    }

    fn forget_subtree(&mut self, key: &Location) {
        let inside = |child: &Location| match (key, child) {
            (Location::Local(root), Location::Local(path)) => path.starts_with(root),
            (
                Location::Ssh {
                    profile: a,
                    path: root,
                },
                Location::Ssh { profile: b, path },
            ) => a == b && std::path::Path::new(path).starts_with(root),
            _ => false,
        };
        self.explorer.expanded.retain(|p| !inside(p));
        self.explorer.pending.retain(|p, _| !inside(p));
        self.explorer.errors.retain(|p, _| !inside(p));
        self.explorer.cached.retain(|p, _| !inside(p));
        self.explorer.tree_rows = None;
        self.update_tree_watch();
    }
    fn expand_folder(&mut self, key: Location, window: &mut Window, cx: &mut Context<Self>) {
        self.explorer.tree_rows = None;
        self.explorer.next += 1;
        let request = self.explorer.next;
        if self.explorer.expanded.insert(key.clone()) {
            self.update_tree_watch();
        }
        self.explorer.pending.insert(key.clone(), request);
        self.explorer.errors.remove(&key);
        cx.notify();
        match key.clone() {
            Location::Local(path) => {
                let task = cx
                    .background_executor()
                    .spawn(async move { model::local_entries(&path) });
                cx.spawn(async move |view, cx| {
                    let result = task.await.map_err(|e| e.to_string());
                    let _ = view.update(cx, |this, cx| {
                        this.finish_listing(&key, request, result, cx);
                    });
                })
                .detach();
            }
            Location::Ssh { profile, path } => {
                let result = self
                    .explorer
                    .profiles
                    .get(&profile)
                    .ok_or_else(|| anyhow::anyhow!("Missing SSH profile"))
                    .and_then(|p| p.spec(Some(&path)));
                match result {
                    Ok(spec) => self.list_workspace_remote(
                        spec,
                        move |this, result, cx| {
                            let entries = result.map(|items| remote_entries(&profile, items));
                            this.finish_listing(&key, request, entries, cx);
                        },
                        window,
                        cx,
                    ),
                    Err(e) => self.finish_listing(&key, request, Err(e.to_string()), cx),
                }
            }
        }
    }

    fn finish_listing(
        &mut self,
        key: &Location,
        request: u64,
        result: Result<Vec<Entry>, String>,
        cx: &mut Context<Self>,
    ) {
        if self.explorer.pending.get(key) != Some(&request) {
            return;
        }
        self.explorer.tree_rows = None;
        self.explorer.pending.remove(key);
        match result {
            Ok(entries) => {
                self.explorer.cached.insert(key.clone(), entries);
            }
            Err(e) => {
                self.explorer.errors.insert(key.clone(), e);
            }
        }
        cx.notify();
    }
}

fn remote_entries(profile: &str, items: Vec<RemoteDirectoryEntry>) -> Vec<Entry> {
    items
        .into_iter()
        .map(|item| Entry {
            name: item.name,
            directory: item.is_dir,
            location: Location::Ssh {
                profile: profile.to_owned(),
                path: item.full_path,
            },
        })
        .collect()
}

/// Read profile preferences on the SSH worker. Tab restoration may precede sidebar hydration.
pub(in crate::fulgur) fn authentication_preferences(id: &str) -> Option<(bool, Option<PathBuf>)> {
    let path =
        crate::fulgur::utils::paths::config_file(crate::fulgur::state::db::STATE_DB_FILE_NAME)
            .ok()?;
    let db =
        rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .ok()?;
    let item: String = db
        .query_row(
            "SELECT item FROM workspace_items WHERE kind='ssh' AND json_extract(item,'$.id') = ?1",
            [id],
            |row| row.get(0),
        )
        .ok()?;
    let profile: Profile = serde_json::from_str(&item).ok()?;
    #[cfg(all(target_os = "macos", feature = "mac-app-store"))]
    if let Some(path) = &profile.identity {
        crate::fulgur::utils::sandbox::restore(path);
    }
    Some((profile.remember, profile.identity))
}
