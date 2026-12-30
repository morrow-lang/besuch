//! A built app: the runner program, then the script's bytecode and permissions.
//!
//! Layout: `runner | bytecode | details | bytecode length | details length | MAGIC`, with
//! both lengths as little-endian `u64`.

use std::io::{self, Read, Seek, SeekFrom};

use crate::permissions::Permissions;

const MAGIC: [u8; 8] = *b"MRWTOOL1";
const TRAILER: u64 = 24;
/// Far above any real script; stops a damaged file from asking for all memory.
const MAX_PART: u64 = 64 << 20;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Payload {
    pub bytecode: Vec<u8>,
    /// Where the script came from, for people to read.
    pub origin: String,
    pub hash: String,
    pub permissions: Permissions,
}

impl Payload {
    /// The bytes to put after the runner.
    pub fn encode(&self) -> Vec<u8> {
        let details = format!(
            "{}\n{}\n{}",
            self.origin,
            self.hash,
            self.permissions.to_lines()
        );
        let mut out = self.bytecode.clone();
        out.extend_from_slice(details.as_bytes());
        for len in [self.bytecode.len(), details.len()] {
            out.extend_from_slice(&u64::try_from(len).unwrap_or(u64::MAX).to_le_bytes());
        }
        out.extend_from_slice(&MAGIC);
        out
    }

    /// Read the payload at the end of `file`, and the length of the runner before it.
    /// Returns `None` when the file has no payload.
    pub fn read(file: &mut (impl Read + Seek)) -> io::Result<Option<(Self, u64)>> {
        let size = file.seek(SeekFrom::End(0))?;
        let Some(trailer_at) = size.checked_sub(TRAILER) else {
            return Ok(None);
        };
        file.seek(SeekFrom::Start(trailer_at))?;
        let (mut code_len, mut details_len, mut magic) = ([0; 8], [0; 8], [0; 8]);
        file.read_exact(&mut code_len)?;
        file.read_exact(&mut details_len)?;
        file.read_exact(&mut magic)?;
        if magic != MAGIC {
            return Ok(None);
        }
        let (code_len, details_len) = (
            u64::from_le_bytes(code_len),
            u64::from_le_bytes(details_len),
        );
        let start = trailer_at
            .checked_sub(details_len)
            .and_then(|at| at.checked_sub(code_len))
            .filter(|_| code_len <= MAX_PART && details_len <= MAX_PART)
            .ok_or_else(|| damaged("its lengths do not fit the file"))?;
        file.seek(SeekFrom::Start(start))?;
        let mut bytecode = Vec::new();
        file.take(code_len).read_to_end(&mut bytecode)?;
        let mut details = String::new();
        file.take(details_len).read_to_string(&mut details)?;
        let mut parts = details.splitn(3, '\n');
        let (Some(origin), Some(hash), Some(rules)) = (parts.next(), parts.next(), parts.next())
        else {
            return Err(damaged("its details are incomplete"));
        };
        let permissions = Permissions::from_lines(rules).map_err(|err| damaged(&err))?;
        Ok(Some((
            Self {
                bytecode,
                origin: origin.to_owned(),
                hash: hash.to_owned(),
                permissions,
            },
            start,
        )))
    }
}

fn damaged(why: &str) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        format!("damaged program: {why}"),
    )
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    #[test]
    fn round_trips_and_rejects_damage() {
        let payload = Payload {
            bytecode: b"code".to_vec(),
            origin: String::from("a.mr"),
            hash: String::from("00"),
            permissions: Permissions::from_lines("read ./\nclock\n").unwrap(),
        };
        let mut file = b"runner".to_vec();
        assert_eq!(Payload::read(&mut Cursor::new(&file)).unwrap(), None);
        file.extend(payload.encode());
        assert_eq!(
            Payload::read(&mut Cursor::new(&file)).unwrap(),
            Some((payload, 6))
        );
        let at = file.len() - 24;
        file[at..at + 8].copy_from_slice(&u64::MAX.to_le_bytes());
        assert!(Payload::read(&mut Cursor::new(&file)).is_err());
    }
}
