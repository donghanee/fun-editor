use super::{
    Explorer, Fulgur, Location,
    model::{ExplorerPane, TreeRoot},
    remote_entries, tr,
};
use crate::fulgur::sync::ssh::sftp::RemoteDirectoryEntry;
use gpui_kit::{Context, Window};

impl Explorer {
    pub(super) fn can_go_to_ssh_parent(&self, location: &Location) -> bool {
        matches!(location, Location::Ssh { path, .. } if !path.trim_end_matches('/').is_empty())
            && self.roots.contains(location)
    }
}

impl Fulgur {
    pub(super) fn go_to_ssh_parent(
        &mut self,
        location: Location,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.explorer.can_go_to_ssh_parent(&location)
            || self.explorer.pending.contains_key(&location)
        {
            return;
        }
        let Location::Ssh { profile, path } = &location else {
            return;
        };
        let Some(profile) = self.explorer.profiles.get(profile) else {
            return;
        };
        let spec = match profile.spec(Some(path)) {
            Ok(spec) => spec,
            Err(err) => return Self::explorer_error(window, cx, err),
        };

        self.explorer.supersede_file_open();
        self.explorer.next += 1;
        let request = self.explorer.next;
        self.explorer.pending.insert(location.clone(), request);
        cx.notify();
        self.list_workspace_remote_parent(
            spec,
            move |this, result, window, cx| {
                if this.explorer.pending.get(&location) != Some(&request) {
                    return;
                }
                this.explorer.pending.remove(&location);
                match result {
                    Ok((parent, entries)) => this.show_ssh_parent(&location, parent, entries),
                    Err(err) if err == tr("Cancelled", "취소되었습니다") => {}
                    Err(err) => Self::explorer_error(window, cx, err),
                }
                cx.notify();
            },
            window,
            cx,
        );
    }

    fn show_ssh_parent(
        &mut self,
        location: &Location,
        parent: String,
        items: Vec<RemoteDirectoryEntry>,
    ) {
        let Location::Ssh { profile, .. } = location else {
            return;
        };
        let Some(root) = self
            .explorer
            .roots
            .iter_mut()
            .find(|root| *root == location)
        else {
            return;
        };
        let parent = Location::Ssh {
            profile: profile.clone(),
            path: parent,
        };
        *root = parent.clone();
        self.forget_subtree(location);
        self.explorer.errors.remove(&parent);
        self.explorer.expanded.insert(parent.clone());
        self.explorer
            .cached
            .insert(parent.clone(), remote_entries(profile, items));

        let parent_row = self.explorer.workspace_row(&parent);
        let selection = if self.explorer.selection_pane == ExplorerPane::Ssh {
            self.explorer.selected.as_mut()
        } else {
            self.explorer.stashed_selection.get_mut(&ExplorerPane::Ssh)
        };
        if let Some(row) = selection
            && matches!(row.root.as_ref(), TreeRoot::Workspace(key) if key == location)
        {
            *row = parent_row;
        }
    }

    pub(super) fn rename_ssh_connection(
        &mut self,
        profile_id: &str,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let name = name.trim();
        if name.is_empty() {
            Self::explorer_error(
                window,
                cx,
                tr("Enter a connection name.", "연결 이름을 입력하세요."),
            );
            return false;
        }
        let Some(profile) = self.explorer.profiles.get(profile_id) else {
            return true;
        };
        if self.explorer.renaming_profiles.contains(profile_id) {
            Self::explorer_error(
                window,
                cx,
                tr(
                    "The connection name is still being saved.",
                    "연결 이름을 저장하는 중입니다.",
                ),
            );
            return false;
        }
        if profile.alias == name {
            return true;
        }
        let Some(store) = &self.explorer.store else {
            self.apply_ssh_connection_name(profile_id, name, cx);
            return true;
        };

        let profile_id = profile_id.to_owned();
        let name = name.to_owned();
        let result = store.rename_connection(profile_id.clone(), name.clone());
        self.explorer.renaming_profiles.insert(profile_id.clone());
        cx.spawn_in(window, async move |view, window| {
            let result = result
                .await
                .map_err(anyhow::Error::from)
                .and_then(|result| result);
            view.update_in(window, |this, window, cx| {
                this.explorer.renaming_profiles.remove(&profile_id);
                match result {
                    Ok(()) => this.apply_ssh_connection_name(&profile_id, &name, cx),
                    Err(err) => Self::explorer_error(
                        window,
                        cx,
                        format!(
                            "{} {err}",
                            tr(
                                "Could not save the connection name.",
                                "연결 이름을 저장하지 못했습니다."
                            )
                        ),
                    ),
                }
            })
        })
        .detach();
        true
    }

    fn apply_ssh_connection_name(&mut self, id: &str, name: &str, cx: &mut Context<Self>) {
        let Some(profile) = self.explorer.profiles.get_mut(id) else {
            return;
        };
        name.clone_into(&mut profile.alias);
        self.explorer.tree_rows = None;
        let favorites = &self.explorer.favorites;
        for row in self
            .explorer
            .selected
            .iter_mut()
            .chain(self.explorer.stashed_selection.values_mut())
        {
            if row.ssh_connection
                && matches!(&row.entry.location, Location::Ssh { profile, .. } if profile == id)
                && !matches!(row.root.as_ref(), TreeRoot::Favorite(key)
                    if favorites.iter().any(|favorite| favorite.location == *key && favorite.alias.is_some()))
            {
                name.clone_into(&mut row.entry.name);
            }
        }
        self.retitle_ssh_shells(id, name, cx);
        cx.notify();
    }
}

#[cfg(all(test, feature = "gpui-test-support"))]
mod tests {
    use super::*;
    use crate::{fulgur::explorer::Profile, test_support::setup_fulgur_with_root};
    use gpui_kit::TestAppContext;

    #[gpui_kit::test]
    fn going_up_replaces_the_visible_root_and_keeps_the_saved_path(cx: &mut TestAppContext) {
        let (app, mut view) = setup_fulgur_with_root(cx);
        view.update(|_, cx| {
            app.update(cx, |this, _| {
                let profile =
                    Profile::new("dev".into(), "ssh://tester@fixture.invalid/~/", true).unwrap();
                let profile_id = profile.id.clone();
                let root = this.install_profile(profile).unwrap();
                let other = this
                    .install_profile(
                        Profile::new("other".into(), "ssh://tester@fixture.invalid/other", true)
                            .unwrap(),
                    )
                    .unwrap();
                this.explorer.set_pane(ExplorerPane::Ssh);
                this.explorer.selected = Some(this.explorer.workspace_row(&root));
                this.explorer.expanded.insert(root.clone());
                this.show_ssh_parent(
                    &root,
                    "/home".into(),
                    vec![RemoteDirectoryEntry {
                        name: "tester".into(),
                        full_path: "/home/tester".into(),
                        is_dir: true,
                    }],
                );

                let parent = Location::Ssh {
                    profile: profile_id.clone(),
                    path: "/home".into(),
                };
                assert_eq!(this.explorer.roots, [parent.clone(), other.clone()]);
                assert!(this.explorer.expanded.contains(&parent));
                assert_eq!(
                    this.explorer.selected.as_ref().unwrap().entry.location,
                    parent
                );
                assert_eq!(this.explorer.cached[&parent][0].name, "tester");
                let spec = this.explorer.profiles[&profile_id].spec(None).unwrap();
                assert_eq!(this.remote_workspace_root(&spec).as_deref(), Some("~/"));

                this.show_ssh_parent(&parent, "/".into(), Vec::new());
                assert!(!this.explorer.can_go_to_ssh_parent(&this.explorer.roots[0]));
                assert_eq!(this.explorer.roots[1], other);
            });
        });
    }
}
