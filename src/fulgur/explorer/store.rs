use super::Location;
use futures::channel::oneshot;
use rusqlite::{Connection, OpenFlags, params};
use std::sync::mpsc;

type Rows = Vec<(String, String)>;
type Reply<T> = oneshot::Sender<anyhow::Result<T>>;
enum Command {
    Load(Reply<Rows>),
    RemoveConnection(String, Reply<()>),
    RenameConnection(String, String, Reply<()>),
    ChangeFavorite(Location, FavoriteChange, Reply<()>),
    Change(String, String, bool, Reply<()>),
}

enum FavoriteChange {
    Rename(String),
    Remove,
}
pub(super) struct WorkspaceStore(mpsc::Sender<Command>);

impl WorkspaceStore {
    pub fn start() -> Self {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let connection = crate::fulgur::utils::paths::config_file(
                crate::fulgur::state::db::STATE_DB_FILE_NAME,
            )
            .and_then(|path| {
                Ok(Connection::open_with_flags(
                    path,
                    OpenFlags::SQLITE_OPEN_READ_WRITE,
                )?)
            });
            for command in rx {
                let db = connection.as_ref().map_err(|e| anyhow::anyhow!("{e}"));
                match command {
                    Command::Load(reply) => {
                        let _ = reply.send(db.and_then(|conn| {
                            let mut stmt = conn
                                .prepare("SELECT kind, item FROM workspace_items ORDER BY rowid")?;
                            Ok(stmt
                                .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
                                .collect::<rusqlite::Result<_>>()?)
                        }));
                    }
                    Command::RemoveConnection(profile, reply) => {
                        let _ = reply.send(db.and_then(|conn| remove_connection(conn, &profile)));
                    }
                    Command::RenameConnection(profile, alias, reply) => {
                        let _ = reply
                            .send(db.and_then(|conn| rename_connection(conn, &profile, &alias)));
                    }
                    Command::ChangeFavorite(location, change, reply) => {
                        let _ = reply
                            .send(db.and_then(|conn| change_favorite(conn, &location, change)));
                    }
                    Command::Change(kind, item, add, reply) => {
                        let _ = reply.send(db.and_then(|conn| {
                            let sql = if add {
                                "INSERT OR IGNORE INTO workspace_items(kind,item) VALUES(?1,?2)"
                            } else {
                                "DELETE FROM workspace_items WHERE kind=?1 AND item=?2"
                            };
                            conn.execute(sql, params![kind, item])?;
                            Ok(())
                        }));
                    }
                }
            }
        });
        Self(tx)
    }
    pub fn load(&self) -> oneshot::Receiver<anyhow::Result<Rows>> {
        let (tx, rx) = oneshot::channel();
        let _ = self.0.send(Command::Load(tx));
        rx
    }
    pub fn remove_connection(&self, profile: String) -> oneshot::Receiver<anyhow::Result<()>> {
        let (tx, rx) = oneshot::channel();
        let _ = self.0.send(Command::RemoveConnection(profile, tx));
        rx
    }
    pub fn rename_connection(
        &self,
        profile: String,
        alias: String,
    ) -> oneshot::Receiver<anyhow::Result<()>> {
        let (tx, rx) = oneshot::channel();
        let _ = self.0.send(Command::RenameConnection(profile, alias, tx));
        rx
    }
    pub fn rename_favorite(
        &self,
        location: Location,
        alias: String,
    ) -> oneshot::Receiver<anyhow::Result<()>> {
        self.change_favorite(location, FavoriteChange::Rename(alias))
    }

    pub fn remove_favorite(&self, location: Location) -> oneshot::Receiver<anyhow::Result<()>> {
        self.change_favorite(location, FavoriteChange::Remove)
    }

    fn change_favorite(
        &self,
        location: Location,
        change: FavoriteChange,
    ) -> oneshot::Receiver<anyhow::Result<()>> {
        let (tx, rx) = oneshot::channel();
        let _ = self.0.send(Command::ChangeFavorite(location, change, tx));
        rx
    }
    pub fn change(
        &self,
        kind: &str,
        item: String,
        add: bool,
    ) -> oneshot::Receiver<anyhow::Result<()>> {
        let (tx, rx) = oneshot::channel();
        let _ = self.0.send(Command::Change(kind.to_owned(), item, add, tx));
        rx
    }
}

fn change_favorite(
    db: &Connection,
    location: &Location,
    change: FavoriteChange,
) -> anyhow::Result<()> {
    // Match field values so names, JSON formatting and field order do not affect identity.
    const FILTER: &str = "kind = 'favorite'
        AND json_extract(item, '$.location.Local') IS json_extract(?1, '$.Local')
        AND json_extract(item, '$.location.Ssh.profile') IS json_extract(?1, '$.Ssh.profile')
        AND json_extract(item, '$.location.Ssh.path') IS json_extract(?1, '$.Ssh.path')";
    let location = serde_json::to_string(location)?;
    match change {
        FavoriteChange::Rename(alias) => {
            let changed = db.execute(
                &format!(
                    "UPDATE workspace_items SET item = json_set(item, '$.alias', ?2)
                    WHERE {FILTER} AND json_extract(item, '$.directory') = 1"
                ),
                params![location, alias],
            )?;
            anyhow::ensure!(changed != 0, "Missing favorite folder");
        }
        FavoriteChange::Remove => {
            db.execute(
                &format!("DELETE FROM workspace_items WHERE {FILTER}"),
                [location],
            )?;
        }
    }
    Ok(())
}

fn rename_connection(db: &Connection, profile: &str, alias: &str) -> anyhow::Result<()> {
    let changed = db.execute(
        "UPDATE workspace_items SET item = json_set(item, '$.alias', ?2)
        WHERE kind = 'ssh' AND json_extract(item, '$.id') = ?1",
        params![profile, alias],
    )?;
    anyhow::ensure!(changed != 0, "Missing SSH profile: {profile}");
    Ok(())
}

/// One atomic deletion also handles profiles serialized by older versions.
fn remove_connection(db: &Connection, profile: &str) -> anyhow::Result<()> {
    db.execute(
        "DELETE FROM workspace_items
        WHERE (kind = 'ssh' AND json_extract(item, '$.id') = ?1)
           OR (kind = 'favorite' AND json_extract(item, '$.location.Ssh.profile') = ?1)",
        [profile],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn favorite_alias_is_local_metadata_and_removal_still_uses_the_location() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(
            "CREATE TABLE workspace_items(kind TEXT, item TEXT, PRIMARY KEY(kind, item))",
        )
        .unwrap();
        let local = r#"{"location":{"Local":"/docs"},"name":"docs","directory":true}"#;
        let ssh = r#"{ "location": {"Ssh":{"path":"/docs","profile":"one"}}, "name":"docs", "directory":true, "future":2 }"#;
        let other_ssh = r#"{"location":{"Ssh":{"profile":"two","path":"/docs"}},"name":"docs","directory":true}"#;
        let file = r#"{"location":{"Local":"/readme"},"name":"readme","directory":false}"#;
        for item in [local, ssh, other_ssh, file] {
            db.execute("INSERT INTO workspace_items VALUES('favorite', ?1)", [item])
                .unwrap();
        }
        let location = Location::Ssh {
            profile: "one".into(),
            path: "/docs".into(),
        };
        change_favorite(&db, &location, FavoriteChange::Rename("서버 문서".into())).unwrap();
        change_favorite(
            &db,
            &Location::Local("/docs".into()),
            FavoriteChange::Rename("내 문서".into()),
        )
        .unwrap();
        assert!(
            change_favorite(
                &db,
                &Location::Local("/readme".into()),
                FavoriteChange::Rename("Read me".into())
            )
            .is_err()
        );

        let read_item = |rowid| {
            db.query_row(
                "SELECT item FROM workspace_items WHERE rowid = ?1",
                [rowid],
                |r| r.get::<_, String>(0),
            )
        };
        let local_favorite: super::super::Favorite =
            serde_json::from_str(&read_item(1).unwrap()).unwrap();
        assert_eq!(local_favorite.entry().name, "내 문서");
        let mut expected: serde_json::Value = serde_json::from_str(ssh).unwrap();
        expected["alias"] = "서버 문서".into();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&read_item(2).unwrap()).unwrap(),
            expected
        );
        assert_eq!(read_item(3).unwrap(), other_ssh);
        assert_eq!(read_item(4).unwrap(), file);
        change_favorite(&db, &location, FavoriteChange::Remove).unwrap();
        assert!(read_item(2).is_err());
        assert_eq!(read_item(3).unwrap(), other_ssh);
    }

    #[test]
    fn renaming_updates_only_the_alias_of_the_saved_profile() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE tabs (id INTEGER PRIMARY KEY)")
            .unwrap();
        db.execute_batch(include_str!("../state/db/migrations/005_workspace.sql"))
            .unwrap();
        let first = serde_json::json!({
            "id": "one", "alias": "dev", "url": "ssh://test@host/~/project", "read_only": true,
            "remember": true, "identity": "/tmp/id", "future_field": 42,
        });
        let second = serde_json::json!({ "id": "two", "alias": "dev" });
        let favorite =
            serde_json::json!({ "location": { "Ssh": { "profile": "one", "path": "~/project" } } });
        for (kind, item) in [("ssh", &first), ("ssh", &second), ("favorite", &favorite)] {
            db.execute(
                "INSERT INTO workspace_items VALUES(?1,?2)",
                params![kind, item.to_string()],
            )
            .unwrap();
        }

        rename_connection(&db, "one", "서버 \"개발\"").unwrap();
        let mut expected = first;
        expected["alias"] = "서버 \"개발\"".into();
        let mut query = db
            .prepare("SELECT item FROM workspace_items ORDER BY rowid")
            .unwrap();
        let values = query
            .query_map([], |row| row.get::<_, String>(0))
            .unwrap()
            .map(|row| serde_json::from_str::<serde_json::Value>(&row.unwrap()).unwrap())
            .collect::<Vec<_>>();
        assert_eq!(values, [expected, second, favorite]);
        assert!(rename_connection(&db, "missing", "unused").is_err());
    }

    #[test]
    fn removes_the_connection_and_only_its_favorites_by_profile_id() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE workspace_items(kind TEXT, item TEXT)")
            .unwrap();
        for (kind, item) in [
            ("ssh", r#"{ "alias":"dev", "id":"one" }"#),
            ("ssh", r#"{ "alias":"dev", "id":"two" }"#),
            (
                "favorite",
                r#"{"location":{"Ssh":{"profile":"one","path":"/docs"}}}"#,
            ),
            (
                "favorite",
                r#"{"location":{"Ssh":{"profile":"two","path":"/docs"}}}"#,
            ),
            ("local", r#""/docs""#),
        ] {
            db.execute("INSERT INTO workspace_items VALUES(?1,?2)", [kind, item])
                .unwrap();
        }
        remove_connection(&db, "one").unwrap();
        remove_connection(&db, "one").unwrap();
        let mut stmt = db
            .prepare("SELECT item FROM workspace_items ORDER BY rowid")
            .unwrap();
        let remaining = stmt
            .query_map([], |row| row.get::<_, String>(0))
            .unwrap()
            .collect::<rusqlite::Result<Vec<_>>>()
            .unwrap();
        assert_eq!(
            remaining,
            [
                r#"{ "alias":"dev", "id":"two" }"#,
                r#"{"location":{"Ssh":{"profile":"two","path":"/docs"}}}"#,
                r#""/docs""#
            ]
        );
    }
}
