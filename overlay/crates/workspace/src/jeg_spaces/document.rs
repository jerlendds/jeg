//! The local machine's ja document. Only the tree crosses client boundaries.
use super::*;
use std::{fs, path::PathBuf};

#[cfg(test)]
pub(super) struct Directory(pub tempfile::TempDir);
#[cfg(test)]
impl gpui::Global for Directory {}

#[derive(Clone)]
pub(super) struct Document(pub PathBuf);

fn unavailable(error: impl std::fmt::Display) -> Error {
    log::warn!("Jeg session document: {error}");
    Error::Unavailable
}

impl Document {
    pub fn local(cx: &App) -> Self {
        #[cfg(test)]
        {
            // Tests install their own isolated directory before opening a session.
            Self(cx.global::<Directory>().0.path().to_owned())
        }
        #[cfg(not(test))]
        {
            let _ = cx;
            Self(db::database_dir().join("sessions"))
        }
    }

    fn lock(&self) -> Result<fs::File, Error> {
        fs::create_dir_all(&self.0).map_err(unavailable)?;
        let file = fs::File::options()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(self.0.join("ja.lock"))
            .map_err(unavailable)?;
        file.try_lock().map_err(|_| Error::Conflict)?;
        Ok(file)
    }

    pub fn read(&self) -> Result<Tree, Error> {
        let data = fs::read(self.0.join("ja")).map_err(unavailable)?;
        let tree: Tree = serde_json::from_slice(&data).map_err(|_| Error::Invalid)?;
        if tree.machine != "local" {
            return Err(Error::Invalid);
        }
        tree.validate()?;
        Ok(tree)
    }

    fn write(&self, name: &str, bytes: &[u8]) -> Result<(), Error> {
        use std::io::Write;
        let mut tmp = tempfile::NamedTempFile::new_in(&self.0).map_err(unavailable)?;
        tmp.write_all(bytes).map_err(unavailable)?;
        tmp.as_file().sync_all().map_err(unavailable)?;
        tmp.persist(self.0.join(name)).map_err(unavailable)?;
        Ok(())
    }

    pub fn open(&self, legacy: Option<&str>) -> Result<Session, Error> {
        let _lock = self.lock()?;
        let mut session = match legacy {
            Some(json) => Session::restore("local", json)?,
            None => Session::new("local".into()),
        };
        if self.0.join("ja").try_exists().map_err(unavailable)? {
            session.refresh(Some(self.read()?))?;
        } else {
            if let Some(json) = legacy {
                if !self.0.join("v1.backup").try_exists().map_err(unavailable)? {
                    self.write("v1.backup", json.as_bytes())?;
                }
            }
            self.publish(session.tree())?;
        }
        Ok(session)
    }

    fn publish(&self, tree: &Tree) -> Result<(), Error> {
        self.write("ja", &serde_json::to_vec(tree).map_err(unavailable)?)
    }

    pub fn commit(&self, expected: u64, next: &Tree) -> Result<(), Error> {
        let _lock = self.lock()?;
        let current = self.read()?;
        if current.revision != expected
            || expected.checked_add(1) != Some(next.revision)
            || next.machine != current.machine
        {
            return Err(Error::Conflict);
        }
        next.validate()?;
        self.publish(next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn migration_and_stale_commit() {
        let dir = tempfile::tempdir().unwrap();
        let doc = Document(dir.path().to_owned());
        let legacy = r#"{"tree":{"machine":"local","revision":3,"spaces":[{"id":"s","workspace":"1","name":null,"tabs":[{"id":"t","name":null,"cwd":"/project","layout":{"Pane":{"id":"p","slot":0,"content":{"Mod":{"owner":"tools","view":"logs"}}}}}]}]},"windows":{}}"#;
        let original = doc.open(Some(legacy)).unwrap();
        assert_eq!(
            fs::read_to_string(dir.path().join("v1.backup")).unwrap(),
            legacy
        );
        let mut next = original.tree().clone();
        next.revision += 1;
        next.spaces[0].name = Some("Work".into());
        doc.commit(3, &next).unwrap();
        assert_eq!(doc.commit(3, &next), Err(Error::Conflict));
        assert_eq!(doc.open(Some(legacy)).unwrap().tree(), &next);
        assert!(
            !fs::read_to_string(dir.path().join("ja"))
                .unwrap()
                .contains("windows")
        );
    }
}
