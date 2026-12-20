ALTER TABLE tabs ADD COLUMN profile_id TEXT;
ALTER TABLE tabs ADD COLUMN profile_read_only INTEGER NOT NULL DEFAULT 0;
CREATE TABLE workspace_items (kind TEXT NOT NULL, item TEXT NOT NULL, PRIMARY KEY(kind, item));
