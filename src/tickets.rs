//! One-time approvals that wait for a person's answer in another program.
//!
//! A check in Claude Code or pi asks before the command runs, so it cannot know the answer. It puts a
//! ticket into the command it asks about. That command runs only after a yes, and the agent
//! never sees it after a no.

use std::fs::{self, File};
use std::io::{self, Read as _};
use std::time::{Duration, SystemTime};

use morrow::sha256::sha256_hex;

use crate::approvals::{Approval, Approvals, data_folder};

const LIFETIME: Duration = Duration::from_hours(24);

#[derive(Debug)]
pub struct Tickets(Approvals);

impl Tickets {
    pub fn open() -> Result<Self, String> {
        Ok(Self(Approvals::at(data_folder()?.join("tickets"))))
    }

    /// Store what a yes would mean for the script `id`, and return the ticket.
    pub fn create(&self, id: &str, approval: &Approval) -> io::Result<String> {
        self.sweep();
        let mut bytes = [0; 16];
        File::open("/dev/urandom")?.read_exact(&mut bytes)?;
        let ticket = u128::from_ne_bytes(bytes);
        let ticket = format!("{ticket:032x}");
        self.0.save(&key(&ticket, id), approval)?;
        Ok(ticket)
    }

    /// Use up a ticket. It counts only for the script it was made for.
    pub fn take(&self, ticket: &str, id: &str) -> Option<Approval> {
        self.sweep();
        let key = key(ticket, id);
        let approval = self.0.get(&key)?;
        // A ticket that cannot be removed could be used again.
        self.0.remove(&key).ok()?;
        Some(approval)
    }

    /// Remove tickets nobody used.
    fn sweep(&self) {
        let now = SystemTime::now();
        for entry in fs::read_dir(self.0.folder())
            .into_iter()
            .flatten()
            .flatten()
        {
            let old = entry
                .metadata()
                .and_then(|data| data.modified())
                .is_ok_and(|time| now.duration_since(time).is_ok_and(|age| age > LIFETIME));
            if old {
                let _ = fs::remove_file(entry.path());
            }
        }
    }
}

/// The files hold only a hash of the ticket, so reading them gives none away.
fn key(ticket: &str, id: &str) -> String {
    format!("{} {id}", sha256_hex(ticket.as_bytes()))
}
