use super::{Entry, Fulgur, Location, model::TreeRoot, tr};
use gpui_kit::{Context, Window};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
pub(super) struct Favorite {
    pub(super) location: Location,
    pub(super) name: String,
    pub(super) directory: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) alias: Option<String>,
}

impl From<Entry> for Favorite {
    fn from(entry: Entry) -> Self {
        Self {
            location: entry.location,
            name: entry.name,
            directory: entry.directory,
            alias: None,
        }
    }
}

impl Favorite {
    pub(super) fn entry(&self) -> Entry {
        Entry {
            location: self.location.clone(),
            name: self.alias.as_ref().unwrap_or(&self.name).clone(),
            directory: self.directory,
        }
    }
}

impl Fulgur {
    pub(super) fn rename_favorite_folder(
        &mut self,
        location: &Location,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let name = name.trim();
        if name.is_empty() {
            Self::explorer_error(
                window,
                cx,
                tr("Enter a favorite name.", "즐겨찾기 이름을 입력하세요."),
            );
            return false;
        }
        let Some(favorite) = self
            .explorer
            .favorites
            .iter()
            .find(|favorite| favorite.directory && favorite.location == *location)
        else {
            return true;
        };
        if self
            .explorer
            .pending_favorite_renames
            .contains_key(location)
        {
            Self::explorer_error(
                window,
                cx,
                tr(
                    "The favorite name is still being saved.",
                    "즐겨찾기 이름을 저장하는 중입니다.",
                ),
            );
            return false;
        }
        if self.explorer.favorite_row(favorite).entry.name == name {
            return true;
        }

        let Some(store) = &self.explorer.store else {
            self.apply_favorite_name(location, name.to_owned(), cx);
            return true;
        };
        let location = location.clone();
        let name = name.to_owned();
        let result = store.rename_favorite(location.clone(), name.clone());
        self.explorer.next += 1;
        let request = self.explorer.next;
        self.explorer
            .pending_favorite_renames
            .insert(location.clone(), request);
        cx.spawn_in(window, async move |view, window| {
            let result = result
                .await
                .map_err(anyhow::Error::from)
                .and_then(|result| result);
            view.update_in(window, |this, window, cx| {
                if this.explorer.pending_favorite_renames.get(&location) != Some(&request) {
                    return;
                }
                this.explorer.pending_favorite_renames.remove(&location);
                match result {
                    Ok(()) => this.apply_favorite_name(&location, name, cx),
                    Err(err) => Self::explorer_error(
                        window,
                        cx,
                        format!(
                            "{} {err}",
                            tr(
                                "Could not save the favorite name.",
                                "즐겨찾기 이름을 저장하지 못했습니다."
                            )
                        ),
                    ),
                }
            })
        })
        .detach();
        true
    }

    fn apply_favorite_name(&mut self, location: &Location, name: String, cx: &mut Context<Self>) {
        let Some(favorite) = self
            .explorer
            .favorites
            .iter_mut()
            .find(|favorite| favorite.location == *location)
        else {
            return;
        };
        for row in self
            .explorer
            .selected
            .iter_mut()
            .chain(self.explorer.stashed_selection.values_mut())
        {
            if row.depth == 0
                && matches!(row.root.as_ref(), TreeRoot::Favorite(key) if key == location)
            {
                row.entry.name.clone_from(&name);
            }
        }
        favorite.alias = Some(name);
        self.explorer.tree_rows = None;
        cx.notify();
    }

    pub(super) fn remove_workspace_favorite(
        &mut self,
        location: &Location,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.explorer.pending_favorite_renames.remove(location);
        if let Some(store) = &self.explorer.store {
            Self::report_workspace_store_error(store.remove_favorite(location.clone()), window, cx);
        }
    }
}
