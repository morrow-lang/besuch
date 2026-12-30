//! Finds a script on disk or on GitHub.
//!
//! A GitHub branch or tag is first turned into a commit, and every file is read from that
//! commit. The script therefore cannot change between two reads.

use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use rustls::crypto::ring;
use ureq::tls::TlsConfig;

use crate::text::{field, plain};

const MAX_FILE: usize = 1 << 20;
const ENTRY_FILE: &str = "main.mr";

/// A GitHub location as typed, before its branch or tag is resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitHubRef {
    owner: String,
    repo: String,
    /// Branch, tag or commit. `HEAD` is the default branch.
    reference: String,
    path: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Location {
    Local(PathBuf),
    GitHub(GitHubRef),
}

impl Location {
    /// Read a path or a GitHub address. Accepts pasted links to a repository, folder or
    /// file, and `github.com/owner/repo/path@version`.
    pub fn parse(text: &str) -> Result<Self, String> {
        let shown = plain(text);
        if text.starts_with("http://") {
            return Err(format!("`{shown}` is not encrypted: use https://"));
        }
        let bare = text.strip_prefix("https://");
        let address = bare.unwrap_or(text);
        let (rest, raw) = if let Some(rest) = address.strip_prefix("github.com/") {
            (rest, false)
        } else if let Some(rest) = address.strip_prefix("raw.githubusercontent.com/") {
            (rest, true)
        } else if bare.is_some() {
            return Err(format!("`{shown}`: only github.com addresses work so far"));
        } else {
            let path = PathBuf::from(text);
            let folder = path.is_dir();
            return Ok(Self::Local(if folder {
                path.join(ENTRY_FILE)
            } else {
                path
            }));
        };
        parse_github(rest, raw)
            .map(Self::GitHub)
            .ok_or_else(|| format!("cannot read `{shown}` as a GitHub address"))
    }
}

fn parse_github(rest: &str, raw: bool) -> Option<GitHubRef> {
    let (rest, version) = rest
        .rsplit_once('@')
        .map_or((rest, None), |(rest, version)| (rest, Some(version)));
    let mut parts = rest.trim_end_matches('/').split('/');
    let owner = parts.next()?;
    let repo = parts.next()?;
    let repo = repo.strip_suffix(".git").unwrap_or(repo);
    let mut path: Vec<&str> = parts.collect();
    let mut linked = None;
    let page = matches!(path.first(), Some(&("blob" | "tree")));
    if !raw && page {
        path.remove(0);
    }
    if raw || page {
        // Raw links may spell a branch as `refs/heads/<branch>`.
        if path.first() == Some(&"refs") {
            path.drain(..path.len().min(2));
        }
        if path.is_empty() {
            return None;
        }
        linked = Some(path.remove(0));
    }
    let names_script = |name: &&str| Path::new(name).extension().is_some_and(|ext| ext == "mr");
    if path.last().is_none_or(|name| !names_script(name)) {
        path.push(ENTRY_FILE);
    }
    let reference = match (version, linked) {
        (Some(_), Some(_)) => return None,
        (version, linked) => version.or(linked).unwrap_or("HEAD"),
    };
    let valid = [owner, repo]
        .into_iter()
        .chain(path.iter().copied())
        .all(is_name)
        && reference.split('/').all(is_name);
    valid.then(|| GitHubRef {
        owner: owner.to_owned(),
        repo: repo.to_owned(),
        reference: reference.to_owned(),
        path: path.join("/"),
    })
}

/// One path segment that needs no escaping in a URL and cannot leave its folder.
fn is_name(text: &str) -> bool {
    !text.is_empty()
        && !text.chars().all(|c| c == '.')
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '+'))
}

/// A script whose files can be read.
#[derive(Debug)]
pub struct Script {
    /// The address without a version. Approvals are stored under it.
    pub id: String,
    /// The address with its exact commit, for people to read.
    pub origin: String,
    pub remote: bool,
    pub entry: String,
    base: Base,
}

#[derive(Debug)]
enum Base {
    Folder(PathBuf),
    Commit { url: String, agent: ureq::Agent },
}

impl Script {
    pub fn open(location: Location) -> Result<Self, String> {
        match location {
            Location::Local(path) => Self::open_local(&path),
            Location::GitHub(found) => Self::open_github(&found),
        }
    }

    fn open_local(path: &Path) -> Result<Self, String> {
        let shown = plain(&path.display().to_string());
        let entry = read_file(path, MAX_FILE).map_err(|err| format!("`{shown}`: {err}"))?;
        let real = path
            .canonicalize()
            .map_err(|err| format!("`{shown}`: {err}"))?;
        Ok(Self {
            id: field(&real.display().to_string()),
            origin: shown,
            remote: false,
            entry,
            base: Base::Folder(path.parent().map(Path::to_path_buf).unwrap_or_default()),
        })
    }

    #[expect(
        deprecated,
        reason = "rustls prefers aws-lc-rs for post-quantum keys; see the README's open points"
    )]
    fn open_github(found: &GitHubRef) -> Result<Self, String> {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .https_only(true)
            .tls_config(
                TlsConfig::builder()
                    .unversioned_rustls_crypto_provider(Arc::new(ring::default_provider()))
                    .build(),
            )
            .timeout_global(Some(Duration::from_secs(30)))
            .user_agent(crate::NAME)
            .build()
            .into();
        let GitHubRef {
            owner,
            repo,
            reference,
            path,
        } = found;
        let commit = get(
            &agent,
            &format!("https://api.github.com/repos/{owner}/{repo}/commits/{reference}"),
            64,
        )
        .map_err(|err| format!("cannot find `{reference}` in github.com/{owner}/{repo}: {err}"))?;
        if commit.len() != 40 || !commit.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(String::from("GitHub did not return a commit"));
        }
        let folder = path.rsplit_once('/').map_or("", |(folder, _)| folder);
        let root = format!("https://raw.githubusercontent.com/{owner}/{repo}/{commit}");
        let entry = get(&agent, &format!("{root}/{path}"), MAX_FILE)
            .map_err(|err| format!("cannot load `{path}` from github.com/{owner}/{repo}: {err}"))?;
        let short: String = commit.chars().take(10).collect();
        Ok(Self {
            id: format!("github.com/{owner}/{repo}/{path}"),
            origin: format!("github.com/{owner}/{repo}/{path}@{short}"),
            remote: true,
            entry,
            base: Base::Commit {
                url: if folder.is_empty() {
                    root
                } else {
                    format!("{root}/{folder}")
                },
                agent,
            },
        })
    }

    /// Read the module `a.b` from `a/b.mr` beside the script.
    pub fn module(&self, name: &str, max: usize) -> Result<String, String> {
        if !name.split('.').all(is_name) {
            return Err(format!("`{}` is not a module name", plain(name)));
        }
        let file = format!("{}.mr", name.replace('.', "/"));
        match &self.base {
            Base::Folder(folder) => read_file(&folder.join(&file), max),
            Base::Commit { url, agent } => get(agent, &format!("{url}/{file}"), max),
        }
        .map_err(|err| format!("`{file}`: {err}"))
    }
}

fn read_file(path: &Path, max: usize) -> Result<String, String> {
    let mut text = String::new();
    let limit = u64::try_from(max).unwrap_or(u64::MAX).saturating_add(1);
    std::fs::File::open(path)
        .and_then(|file| file.take(limit).read_to_string(&mut text))
        .map_err(|err| err.to_string())?;
    if text.len() > max {
        return Err(format!("larger than {max} bytes"));
    }
    Ok(text)
}

fn get(agent: &ureq::Agent, url: &str, max: usize) -> Result<String, String> {
    let mut response = agent
        .get(url)
        .header("Accept", "application/vnd.github.sha")
        .call()
        .map_err(|err| match err {
            ureq::Error::StatusCode(404 | 422) => String::from("not found, or private"),
            ureq::Error::StatusCode(403 | 429) => {
                String::from("GitHub's hourly limit is used up; try again later")
            }
            other => other.to_string(),
        })?;
    response
        .body_mut()
        .with_config()
        .limit(u64::try_from(max).unwrap_or(u64::MAX))
        .read_to_string()
        .map_err(|err| err.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn github(text: &str) -> String {
        match Location::parse(text) {
            Ok(Location::GitHub(g)) => format!("{} {} {} {}", g.owner, g.repo, g.reference, g.path),
            other => format!("{other:?}"),
        }
    }

    #[test]
    fn reads_addresses_people_paste() {
        for (text, expected) in [
            ("github.com/a/b", "a b HEAD main.mr"),
            ("https://github.com/a/b.git", "a b HEAD main.mr"),
            ("github.com/a/b/tools@v1.2", "a b v1.2 tools/main.mr"),
            ("github.com/a/b/x.mr@feat/one", "a b feat/one x.mr"),
            ("https://github.com/a/b/blob/main/t/x.mr", "a b main t/x.mr"),
            ("https://github.com/a/b/tree/main/t", "a b main t/main.mr"),
            (
                "https://raw.githubusercontent.com/a/b/refs/heads/main/x.mr",
                "a b main x.mr",
            ),
        ] {
            assert_eq!(github(text), expected, "{text}");
        }
    }

    #[test]
    fn rejects_addresses_that_could_mislead() {
        for bad in [
            "http://github.com/a/b",
            "https://example.com/a/b",
            "https://github.com.evil.test/a/b",
            "github.com/a",
            "github.com/a/../b",
            "github.com/a/b/../../c/d.mr",
            "github.com/a/b/x.mr?token=1",
            "github.com/a/b/%2e%2e/x.mr",
            "github.com/a/b/x.mr@../../c",
        ] {
            assert!(Location::parse(bad).is_err(), "{bad}");
        }
    }
}
