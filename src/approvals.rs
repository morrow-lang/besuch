//! Remembers which version of a remote script a person allowed, and with what permissions.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::danger::Level;
use crate::permissions::Decision;

/// The last version of one script that was allowed to run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Approval {
    pub hash: String,
    /// The danger the person accepted.
    pub level: Level,
    pub decision: Decision,
}

/// Besuch's folder in `$XDG_DATA_HOME`, or in `~/.local/share`.
pub fn data_folder() -> Result<PathBuf, String> {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| std::env::home_dir().map(|home| home.join(".local/share")))
        .map(|data| data.join(crate::NAME))
        .ok_or_else(|| String::from("cannot find your home folder"))
}

#[derive(Debug)]
pub struct Approvals {
    folder: PathBuf,
}

impl Approvals {
    pub fn open() -> Result<Self, String> {
        Ok(Self {
            folder: data_folder()?.join("approvals"),
        })
    }

    pub const fn at(folder: PathBuf) -> Self {
        Self { folder }
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// The stored approval. A missing or unreadable one counts as none, so the person is
    /// asked again.
    pub fn get(&self, id: &str) -> Option<Approval> {
        let text = fs::read_to_string(self.file(id)).ok()?;
        let mut parts = text.splitn(4, '\n');
        let (stored_id, hash, level, rules) =
            (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
        (stored_id == id).then_some(())?;
        Some(Approval {
            hash: hash.to_owned(),
            level: Level::parse(level)?,
            decision: Decision::from_lines(rules).ok()?,
        })
    }

    pub fn save(&self, id: &str, approval: &Approval) -> io::Result<()> {
        fs::create_dir_all(&self.folder)?;
        let file = self.file(id);
        let temporary = file.with_extension(format!("{}.tmp", std::process::id()));
        let text = format!(
            "{id}\n{}\n{}\n{}",
            approval.hash,
            approval.level.word(),
            approval.decision.to_lines()
        );
        fs::write(&temporary, text)?;
        fs::rename(temporary, file)
    }

    pub fn remove(&self, id: &str) -> io::Result<()> {
        fs::remove_file(self.file(id))
    }

    fn file(&self, id: &str) -> PathBuf {
        self.folder.join(morrow::sha256::sha256_hex(id.as_bytes()))
    }
}
