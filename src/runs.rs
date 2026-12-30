//! Remembers how long each script took on this computer, to say what is usual.

use std::fs;
use std::io;
use std::path::PathBuf;
use std::time::Duration;

use crate::clock::{Alarm, spoken};

/// Older runs say little about today's files.
const KEEP: usize = 10;
/// Fewer runs than this are not enough to call one unusual.
const ENOUGH: usize = 3;
const MARGIN: Duration = Duration::from_secs(2);

/// What a run cost.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Cost {
    /// Working time, without waiting for a person.
    pub time: Duration,
    /// Morrow's count of calculation steps. The same input always costs the same.
    pub fuel: u64,
    /// The most memory in use at one time, in bytes.
    pub memory: u64,
}

/// The last successful runs of one script, oldest first.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct History(Vec<Cost>);

impl History {
    fn sorted(&self) -> Vec<Duration> {
        let mut times: Vec<_> = self.0.iter().map(|cost| cost.time).collect();
        times.sort_unstable();
        times
    }

    pub const fn len(&self) -> usize {
        self.0.len()
    }

    pub const fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The middle run, so one slow run does not count.
    pub fn usual(&self) -> Option<Duration> {
        let times = self.sorted();
        times.get(times.len() / 2).copied()
    }

    /// When a run counts as unusually long: well above everything seen before.
    pub fn alarm(&self) -> Option<Alarm> {
        let slowest = self.sorted().last().copied()?;
        (self.len() >= ENOUGH).then_some(Alarm {
            after: slowest
                .saturating_mul(3)
                .max(slowest.saturating_add(MARGIN)),
            usual: self.usual()?,
        })
    }

    /// One sentence for people, or `None` before the first run.
    pub fn describe(&self) -> Option<String> {
        let usual = self.usual()?;
        let slowest = self.sorted().last().copied()?;
        let (usual, slowest) = (spoken(usual), spoken(slowest));
        let runs = match self.len() {
            1 => String::from("one run"),
            count => format!("{count} runs"),
        };
        Some(if usual == slowest {
            format!("Took {usual} in {runs} on this computer.")
        } else {
            format!("Usually {usual}, at most {slowest} in {runs} on this computer.")
        })
    }
}

#[derive(Debug)]
pub struct Runs {
    folder: PathBuf,
}

impl Runs {
    /// Use the same data folder as the approvals.
    pub fn open() -> Result<Self, String> {
        Ok(Self {
            folder: crate::approvals::data_folder()?.join("runs"),
        })
    }

    /// Earlier runs. A damaged file counts as no runs.
    pub fn get(&self, id: &str) -> History {
        let text = fs::read_to_string(self.file(id)).unwrap_or_default();
        let mut lines = text.lines();
        if lines.next() != Some(id) {
            return History::default();
        }
        let read = |line: &str| {
            let mut numbers = line.split(' ').map(str::parse::<u64>);
            let mut next = || numbers.next()?.ok();
            Some(Cost {
                time: Duration::from_micros(next()?),
                fuel: next()?,
                memory: next()?,
            })
        };
        History(lines.map(read).collect::<Option<_>>().unwrap_or_default())
    }

    pub fn add(&self, id: &str, cost: Cost) -> io::Result<()> {
        let mut costs = self.get(id).0;
        costs.push(cost);
        let old = costs.len().saturating_sub(KEEP);
        let text = costs
            .iter()
            .skip(old)
            .fold(format!("{id}\n"), |text, cost| {
                let time = cost.time.as_micros();
                text + &format!("{time} {} {}\n", cost.fuel, cost.memory)
            });
        fs::create_dir_all(&self.folder)?;
        let file = self.file(id);
        let temporary = file.with_extension(format!("{}.tmp", std::process::id()));
        fs::write(&temporary, text)?;
        fs::rename(temporary, file)
    }

    fn file(&self, id: &str) -> PathBuf {
        self.folder.join(morrow::sha256::sha256_hex(id.as_bytes()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn history(times: &[u64]) -> History {
        let cost = |ms: &u64| Cost {
            time: Duration::from_millis(*ms),
            ..Cost::default()
        };
        History(times.iter().map(cost).collect())
    }

    #[test]
    fn one_slow_run_does_not_become_usual() {
        let history = history(&[1000, 1100, 9000]);
        assert_eq!(
            history.describe().unwrap(),
            "Usually 1.1 s, at most 9.0 s in 3 runs on this computer."
        );
        assert_eq!(history.alarm().unwrap().after, Duration::from_secs(27));
    }

    #[test]
    fn quick_scripts_get_a_margin_and_new_ones_no_alarm() {
        assert_eq!(
            history(&[1, 1, 2]).alarm().unwrap().after,
            Duration::from_millis(2002)
        );
        assert_eq!(history(&[1, 1]).alarm(), None);
        assert_eq!(history(&[]).describe(), None);
        assert_eq!(
            history(&[5]).describe().unwrap(),
            "Took under 0.1 s in one run on this computer."
        );
    }

    #[test]
    fn keeps_the_last_ten_runs_of_each_script() {
        let folder = std::env::temp_dir().join(format!("besuch-runs-{}", std::process::id()));
        let runs = Runs {
            folder: folder.clone(),
        };
        for fuel in 0..12 {
            let cost = Cost {
                fuel,
                ..Cost::default()
            };
            runs.add("a.mr", cost).unwrap();
        }
        let kept = runs.get("a.mr");
        assert_eq!((kept.len(), kept.0[0].fuel), (10, 2));
        assert!(runs.get("b.mr").is_empty());
        fs::write(runs.file("a.mr"), "a.mr\n1 x 2\n").unwrap();
        assert!(runs.get("a.mr").is_empty());
        fs::remove_dir_all(folder).unwrap();
    }
}
