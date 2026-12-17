use anyhow::{Result, ensure};
use opencode_ai::Message;
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::path::Path;

pub struct Session {
    db: Connection,
    id: i64,
}

pub fn open(home: &Path) -> Result<Connection> {
    let db = Connection::open(home.join("history.db"))?;
    db.execute_batch("PRAGMA journal_mode=WAL;
    CREATE TABLE IF NOT EXISTS session(id INTEGER PRIMARY KEY,project TEXT NOT NULL,title TEXT NOT NULL,remote TEXT);
    CREATE TABLE IF NOT EXISTS step(id INTEGER PRIMARY KEY,session INTEGER NOT NULL REFERENCES session(id),role TEXT NOT NULL,display TEXT NOT NULL,messages TEXT NOT NULL);
    CREATE INDEX IF NOT EXISTS by_session ON step(session,id);")?;
    Ok(db)
}

pub fn sessions(home: &Path, project: &str) -> Result<Value> {
    let db = open(home)?;
    let mut q = db.prepare("SELECT id,title FROM session WHERE project=? ORDER BY id DESC")?;
    Ok(Value::Array(
        q.query_map([project], |r| {
            Ok(json!({"id":r.get::<_,i64>(0)?,"title":r.get::<_,String>(1)?}))
        })?
        .collect::<Result<_, _>>()?,
    ))
}

impl Session {
    pub fn load(home: &Path, project: &str, id: i64) -> Result<Self> {
        let db = open(home)?;
        ensure!(
            db.query_row(
                "SELECT EXISTS(SELECT 1 FROM session WHERE id=? AND project=?)",
                params![id, project],
                |r| r.get::<_, bool>(0)
            )?,
            "Unknown session"
        );
        Ok(Self { db, id })
    }
    pub fn create(home: &Path, project: &str, title: &str) -> Result<i64> {
        let db = open(home)?;
        db.execute(
            "INSERT INTO session(project,title) VALUES (?,?)",
            params![project, title.chars().take(64).collect::<String>()],
        )?;
        Ok(db.last_insert_rowid())
    }
    pub fn remote(&self) -> Result<Option<String>> {
        Ok(self
            .db
            .query_row("SELECT remote FROM session WHERE id=?", [self.id], |r| {
                r.get(0)
            })?)
    }
    pub fn set_remote(&self, key: &str) -> Result<()> {
        self.db.execute(
            "UPDATE session SET remote=? WHERE id=?",
            params![key, self.id],
        )?;
        Ok(())
    }
    pub fn append(&self, role: &str, display: &str, messages: &[Message]) -> Result<()> {
        self.db.execute(
            "INSERT INTO step(session,role,display,messages) VALUES (?,?,?,?)",
            params![self.id, role, display, serde_json::to_string(messages)?],
        )?;
        Ok(())
    }
    pub fn history(&self) -> Result<Value> {
        let mut q = self
            .db
            .prepare("SELECT role,display FROM step WHERE session=? ORDER BY id")?;
        Ok(Value::Array(
            q.query_map([self.id], |r| {
                Ok(json!({"role":r.get::<_,String>(0)?,"text":r.get::<_,String>(1)?}))
            })?
            .collect::<Result<_, _>>()?,
        ))
    }
    // Keep complete steps. Never send an orphaned tool result after trimming.
    pub fn context(&self) -> Result<Vec<Message>> {
        let mut q = self
            .db
            .prepare("SELECT role,messages FROM step WHERE session=? ORDER BY id DESC LIMIT 64")?;
        let mut rows = q.query([self.id])?;
        let mut bytes = 0;
        let mut groups = vec![];
        let mut boundary = 0;
        while let Some(r) = rows.next()? {
            let data: String = r.get(1)?;
            bytes += data.len();
            if bytes > 196608 && boundary > 0 {
                break;
            }
            groups.push(serde_json::from_str::<Vec<Message>>(&data)?);
            if r.get::<_, String>(0)? == "user" {
                boundary = groups.len()
            }
        }
        if boundary > 0 {
            groups.truncate(boundary)
        }
        Ok(groups.into_iter().rev().flatten().collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn persists_and_separates_projects() -> Result<()> {
        let t = tempfile::tempdir()?;
        let h = t.path();
        let id = Session::create(h, "one", "chat")?;
        Session::load(h, "one", id)?.append("user", "hello", &[Message::user("hello")])?;
        assert!(Session::load(h, "two", id).is_err());
        assert_eq!(Session::load(h, "one", id)?.context()?[0].text(), "hello");
        Ok(())
    }
}
