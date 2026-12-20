//! Watch explicitly expanded local folders and coalesce filesystem bursts.
use futures::{StreamExt, channel::mpsc};
use notify::{Event, EventKind, RecursiveMode, Watcher};
use parking_lot::Mutex;
use std::{
    collections::HashSet,
    path::PathBuf,
    sync::{Arc, mpsc as sync},
};

pub(super) struct TreeWatch(sync::Sender<HashSet<PathBuf>>);

impl TreeWatch {
    pub fn start() -> (Self, mpsc::Receiver<()>, Arc<Mutex<HashSet<PathBuf>>>) {
        let (changed_tx, changed_rx) = mpsc::channel(1);
        let (set_tx, set_rx) = sync::channel::<HashSet<PathBuf>>();
        let changed = Arc::new(Mutex::new(HashSet::new()));
        let queue = Arc::clone(&changed);
        std::thread::spawn(move || {
            let mut changed_tx = changed_tx;
            let mut active_paths: HashSet<PathBuf> = HashSet::new();
            let Ok(mut watcher) =
                notify::recommended_watcher(move |event: notify::Result<Event>| {
                    let Ok(event) = event else { return };
                    if matches!(
                        event.kind,
                        EventKind::Access(_)
                            | EventKind::Modify(notify::event::ModifyKind::Data(_))
                    ) {
                        return;
                    }
                    let mut queue = queue.lock();
                    for path in event.paths {
                        if let Some(parent) = path.parent() {
                            queue.insert(parent.to_owned());
                        }
                    }
                    let _ = changed_tx.try_send(());
                })
            else {
                return;
            };
            for wanted in set_rx {
                for old in active_paths.difference(&wanted) {
                    let _ = watcher.unwatch(old);
                }
                active_paths.retain(|path| wanted.contains(path));
                for path in wanted {
                    if !active_paths.contains(&path)
                        && watcher.watch(&path, RecursiveMode::NonRecursive).is_ok()
                    {
                        active_paths.insert(path);
                    }
                }
            }
        });
        (Self(set_tx), changed_rx, changed)
    }
    pub fn update(&self, paths: HashSet<PathBuf>) {
        let _ = self.0.send(paths);
    }
}

impl super::Fulgur {
    pub(super) fn start_tree_watch(
        &mut self,
        window: &mut gpui_kit::Window,
        cx: &mut gpui_kit::Context<Self>,
    ) {
        let (watch, mut rx, changed) = TreeWatch::start();
        self.explorer.watcher = Some(watch);
        cx.spawn_in(window, async move |view, w| {
            while rx.next().await.is_some() {
                w.background_executor()
                    .timer(std::time::Duration::from_millis(90))
                    .await;
                let paths = std::mem::take(&mut *changed.lock());
                w.update(|w, cx| {
                    view.update(cx, |this, cx| {
                        for path in paths {
                            let loc = super::Location::Local(path);
                            if this.explorer.expanded.contains(&loc) {
                                this.expand_folder(loc, w, cx);
                            }
                        }
                    })
                })??;
            }
            anyhow::Ok(())
        })
        .detach();
    }
    pub(super) fn update_tree_watch(&self) {
        if let Some(watcher) = &self.explorer.watcher {
            watcher.update(
                self.explorer
                    .expanded
                    .iter()
                    .filter_map(|loc| match loc {
                        super::Location::Local(path) => Some(path.clone()),
                        super::Location::Ssh { .. } => None,
                    })
                    .collect(),
            );
        }
    }
}
