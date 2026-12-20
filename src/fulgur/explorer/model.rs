// Modified for Fun Editor. Original Fulgur license and notices apply.
use super::Favorite;
use crate::fulgur::sync::ssh::url::{RemoteSpec, parse_remote_url};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    rc::Rc,
};
use uuid::Uuid;

#[derive(Clone, Debug, Hash, Eq, PartialEq, Serialize, Deserialize)]
pub(super) enum Location {
    Local(PathBuf),
    Ssh { profile: String, path: String },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Profile {
    pub id: String,
    pub alias: String,
    pub url: String,
    pub read_only: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub remember: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub identity: Option<PathBuf>,
}

impl Profile {
    pub fn new(alias: String, url: &str, read_only: bool) -> anyhow::Result<Self> {
        let spec = parse_remote_url(url)?;
        anyhow::ensure!(
            spec.password_in_url.is_none(),
            "Enter credentials only in the authentication dialog."
        );
        anyhow::ensure!(!alias.trim().is_empty(), "Enter a profile name.");
        Ok(Self {
            id: Uuid::new_v4().to_string(),
            alias,
            url: super::format_remote_url(&spec),
            read_only,
            remember: false,
            identity: None,
        })
    }
    pub fn spec(&self, path: Option<&str>) -> anyhow::Result<RemoteSpec> {
        let mut spec = parse_remote_url(&self.url)?;
        spec.profile_id = Some(self.id.clone());
        spec.profile_read_only = self.read_only;
        if let Some(path) = path {
            path.clone_into(&mut spec.path);
        }
        Ok(spec)
    }
}

#[derive(Clone, Debug)]
pub(super) struct Entry {
    pub location: Location,
    pub name: String,
    pub directory: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum TreeRoot {
    Favorite(Location),
    Workspace(Location),
}

#[derive(Clone, Debug)]
pub(super) struct TreeRow {
    pub(super) root: Rc<TreeRoot>,
    pub(super) depth: usize,
    pub(super) ssh_connection: bool,
    pub(super) entry: Entry,
}

impl TreeRow {
    pub(super) fn same_item(&self, other: &Self) -> bool {
        self.root == other.root && self.entry.location == other.entry.location
    }
}

pub(super) fn local_entries(path: &Path) -> anyhow::Result<Vec<Entry>> {
    let mut entries = Vec::new();
    for item in fs::read_dir(path)? {
        let item = item?;
        let kind = item.file_type()?;
        // Never descend through directory symlinks. File symlinks may be opened.
        entries.push(Entry {
            name: item.file_name().to_string_lossy().into_owned(),
            directory: kind.is_dir(),
            location: Location::Local(item.path()),
        });
    }
    entries
        .sort_by_cached_key(|item| (!item.directory, item.name.to_lowercase(), item.name.clone()));
    Ok(entries)
}

/// The explorer shows one pane at a time. Each tree pane keeps its own selection and scroll.
#[derive(Clone, Copy, Debug, Default, Hash, Eq, PartialEq)]
pub(in crate::fulgur) enum ExplorerPane {
    #[default]
    Files,
    Ssh,
    Git,
}

impl ExplorerPane {
    pub(in crate::fulgur) const ALL: [Self; 3] = [Self::Files, Self::Ssh, Self::Git];

    pub(in crate::fulgur) fn is_tree(self) -> bool {
        self != Self::Git
    }

    /// Whether a top-level root or favorite belongs to this pane's tree.
    pub(super) fn owns(self, location: &Location) -> bool {
        matches!(
            (self, location),
            (Self::Files, Location::Local(_)) | (Self::Ssh, Location::Ssh { .. })
        )
    }

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Files => super::tr("Files", "파일"),
            Self::Ssh => "SSH",
            Self::Git => "Git",
        }
    }
}

#[derive(Default)]
pub(in crate::fulgur) struct Explorer {
    pub(super) roots: Vec<Location>,
    pub(super) profiles: HashMap<String, Profile>,
    pub(super) renaming_profiles: HashSet<String>,
    pub(super) favorites: Vec<Favorite>,
    pub(super) pending_favorite_renames: HashMap<Location, u64>,
    pub(super) expanded: HashSet<Location>,
    pub(super) cached: HashMap<Location, Vec<Entry>>,
    pub(super) pending: HashMap<Location, u64>,
    pub(super) errors: HashMap<Location, String>,
    pub(super) next: u64,
    pub(super) opening_file: super::file_open::PendingFile,
    pub(super) selected: Option<TreeRow>,
    pub(super) hidden: bool,
    pub(in crate::fulgur) collapsed: bool,
    pub(super) store: Option<super::store::WorkspaceStore>,
    pub(super) initialized: bool,
    pub(super) watcher: Option<super::watch::TreeWatch>,
    pub(super) tree_rows: Option<Rc<Vec<TreeRow>>>,
    pub(super) focus: Option<gpui_kit::FocusHandle>,
    pub(super) scroll: gpui_kit::UniformListScrollHandle,
    pub(in crate::fulgur) pane: ExplorerPane,
    /// The tree pane that owns `selected`. It stays put while Git is shown.
    pub(super) selection_pane: ExplorerPane,
    pub(super) stashed_selection: HashMap<ExplorerPane, TreeRow>,
    pub(super) ssh_scroll: gpui_kit::UniformListScrollHandle,
    pub(super) git_scroll: gpui_kit::UniformListScrollHandle,
    pub(super) git: super::git_panel::GitState,
}

impl Explorer {
    /// Switch panes. `selected` keeps the last tree selection while Git is shown.
    pub(in crate::fulgur) fn set_pane(&mut self, pane: ExplorerPane) {
        if self.pane == pane {
            return;
        }
        if pane.is_tree() && pane != self.selection_pane {
            let restored = self.stashed_selection.remove(&pane);
            if let Some(previous) = std::mem::replace(&mut self.selected, restored) {
                self.stashed_selection.insert(self.selection_pane, previous);
            }
            self.selection_pane = pane;
        }
        self.pane = pane;
        self.tree_rows = None;
    }

    pub(super) fn tree_scroll(&self) -> &gpui_kit::UniformListScrollHandle {
        if self.pane == ExplorerPane::Ssh {
            &self.ssh_scroll
        } else {
            &self.scroll
        }
    }

    /// Rows of the current tree pane. Git has no tree rows.
    pub(super) fn pane_entries(&self) -> Vec<TreeRow> {
        let pane = self.pane;
        if pane.is_tree() {
            self.rows(|location| pane.owns(location))
        } else {
            Vec::new()
        }
    }

    /// Rows of every tree, ignoring panes. Rendering uses `pane_entries`.
    #[cfg(test)]
    pub(super) fn entries(&self) -> Vec<TreeRow> {
        self.rows(|_| true)
    }

    pub(super) fn workspace_row(&self, key: &Location) -> TreeRow {
        let name = match key {
            Location::Local(path) => path.file_name().map_or_else(
                || path.display().to_string(),
                |s| s.to_string_lossy().into_owned(),
            ),
            Location::Ssh { profile, .. } => self
                .profiles
                .get(profile)
                .map_or_else(|| profile.clone(), |p| p.alias.clone()),
        };
        TreeRow {
            root: Rc::new(TreeRoot::Workspace(key.clone())),
            depth: 0,
            ssh_connection: matches!(key, Location::Ssh { .. }),
            entry: Entry {
                location: key.clone(),
                name,
                directory: true,
            },
        }
    }

    pub(super) fn favorite_row(&self, favorite: &Favorite) -> TreeRow {
        let mut entry = favorite.entry();
        let ssh_connection =
            matches!(&entry.location, Location::Ssh { .. }) && self.roots.contains(&entry.location);
        if favorite.alias.is_none()
            && ssh_connection
            && let Location::Ssh { profile, .. } = &entry.location
            && let Some(profile) = self.profiles.get(profile)
        {
            entry.name.clone_from(&profile.alias);
        }
        TreeRow {
            root: Rc::new(TreeRoot::Favorite(entry.location.clone())),
            depth: 0,
            ssh_connection,
            entry,
        }
    }

    fn rows(&self, include: impl Fn(&Location) -> bool) -> Vec<TreeRow> {
        let mut result = Vec::new();
        let mut stack: Vec<_> = self
            .roots
            .iter()
            .filter(|key| include(key))
            .rev()
            .map(|key| self.workspace_row(key))
            .chain(
                self.favorites
                    .iter()
                    .filter(|entry| include(&entry.location))
                    .rev()
                    .map(|favorite| self.favorite_row(favorite)),
            )
            .collect();
        while let Some(row) = stack.pop() {
            if row.entry.directory
                && self.expanded.contains(&row.entry.location)
                && let Some(children) = self.cached.get(&row.entry.location)
            {
                stack.extend(
                    children
                        .iter()
                        .rev()
                        .filter(|e| self.hidden || !e.name.starts_with('.'))
                        .cloned()
                        .map(|entry| TreeRow {
                            root: Rc::clone(&row.root),
                            depth: row.depth + 1,
                            ssh_connection: false,
                            entry,
                        }),
                );
            }
            result.push(row);
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ssh_favorite_name_can_differ_from_the_live_connection_name() {
        let profile = Profile::new("dev".into(), "ssh://test@host/docs", true).unwrap();
        let id = profile.id.clone();
        let location = Location::Ssh {
            profile: id.clone(),
            path: "/docs".into(),
        };
        let mut explorer = Explorer {
            roots: vec![location.clone()],
            ..Default::default()
        };
        explorer.profiles.insert(id.clone(), profile);
        let mut favorite = Favorite::from(Entry {
            location: location.clone(),
            name: "docs".into(),
            directory: true,
        });
        assert_eq!(explorer.favorite_row(&favorite).entry.name, "dev");

        favorite.alias = Some("내 문서".into());
        explorer.profiles.get_mut(&id).unwrap().alias = "server".into();
        assert_eq!(explorer.favorite_row(&favorite).entry.name, "내 문서");
        assert_eq!(explorer.workspace_row(&location).entry.name, "server");
    }
    #[test]
    fn profiles_never_persist_passwords() {
        assert!(Profile::new("dev".into(), "ssh://user:secret@host/", false).is_err());
        let a = Profile::new("a".into(), "ssh://user@host/", true).unwrap();
        let b = Profile::new("b".into(), "ssh://user@host/", false).unwrap();
        assert_ne!(a.id, b.id);
        assert!(a.spec(Some("/etc/test")).unwrap().profile_read_only);
    }
    fn row(location: Location) -> TreeRow {
        TreeRow {
            root: Rc::new(TreeRoot::Workspace(location.clone())),
            depth: 0,
            ssh_connection: false,
            entry: Entry {
                location,
                name: "x".into(),
                directory: true,
            },
        }
    }

    #[test]
    fn panes_separate_trees_and_keep_their_selection() {
        let local = Location::Local("/tmp/fixture".into());
        let remote = Location::Ssh {
            profile: "p".into(),
            path: "/srv".into(),
        };
        let mut explorer = Explorer {
            roots: vec![local.clone(), remote.clone()],
            favorites: vec![
                Entry {
                    location: remote.clone(),
                    name: "srv".into(),
                    directory: true,
                }
                .into(),
            ],
            ..Default::default()
        };
        assert_eq!(explorer.pane, ExplorerPane::Files);
        let files: Vec<_> = explorer.pane_entries();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].entry.location, local);
        assert_eq!(explorer.entries().len(), 3);

        explorer.selected = Some(row(local.clone()));
        explorer.tree_rows = Some(Rc::new(Vec::new()));
        explorer.set_pane(ExplorerPane::Ssh);
        assert!(explorer.tree_rows.is_none());
        assert!(explorer.selected.is_none());
        assert_eq!(explorer.pane_entries().len(), 2);
        assert!(
            explorer
                .pane_entries()
                .iter()
                .all(|r| matches!(r.entry.location, Location::Ssh { .. }))
        );
        explorer.selected = Some(row(remote.clone()));

        // Git keeps the last tree selection for the selected-folder fallback.
        explorer.set_pane(ExplorerPane::Git);
        assert!(explorer.pane_entries().is_empty());
        assert_eq!(explorer.selected.as_ref().unwrap().entry.location, remote);
        explorer.set_pane(ExplorerPane::Ssh);
        assert_eq!(explorer.selected.as_ref().unwrap().entry.location, remote);
        explorer.set_pane(ExplorerPane::Git);
        explorer.set_pane(ExplorerPane::Files);
        assert_eq!(explorer.selected.as_ref().unwrap().entry.location, local);
        explorer.set_pane(ExplorerPane::Ssh);
        assert_eq!(explorer.selected.as_ref().unwrap().entry.location, remote);
    }

    #[cfg(unix)]
    #[test]
    fn directory_links_are_leaves() {
        let dir = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(dir.path(), dir.path().join("loop")).unwrap();
        assert!(!local_entries(dir.path()).unwrap()[0].directory);
    }
}
