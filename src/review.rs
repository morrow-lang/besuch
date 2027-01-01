//! The choices a person makes before a script runs.

use crate::approvals::Approval;
use crate::danger::{Danger, Level, Place, out_of_reach, rate};
use crate::permissions::{Decision, Declaration, Permissions, Rule};
use crate::plan::Plan;

/// One permission with its switch.
#[derive(Debug, Clone)]
pub struct Row {
    pub declaration: Declaration,
    pub on: bool,
    /// The script did not ask for this when it was last allowed.
    pub new: bool,
    /// Where the code uses this kind of access.
    pub uses: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Review {
    pub rows: Vec<Row>,
    pub place: Place,
    /// How long earlier runs took, as a sentence.
    pub time: Option<String>,
}

/// Which optional permissions start switched on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Optional {
    Off,
    On,
}

impl Review {
    /// Start from the earlier answer if there is one, then apply `--allow` and `--block`.
    pub fn new(
        plan: &Plan,
        place: Place,
        optional: Optional,
        before: Option<&Approval>,
        allow: &[Rule],
        block: &[Rule],
    ) -> Result<Self, String> {
        for rule in block {
            if !plan.declared.iter().any(|known| known.rule == *rule) {
                return Err(format!(
                    "cannot block `{rule}`: the script does not ask for it"
                ));
            }
        }
        let mut rows: Vec<Row> = plan
            .declared
            .iter()
            .map(|declaration| {
                let rule = &declaration.rule;
                let was_on = before.is_some_and(|before| before.decision.allowed.contains(rule));
                let was_off = before.is_some_and(|before| before.decision.blocked.contains(rule));
                let start = if was_on || was_off {
                    was_on
                } else {
                    !declaration.optional || optional == Optional::On
                };
                Row {
                    on: (start || allow.contains(rule)) && !block.contains(rule),
                    new: before.is_some() && !was_on && !was_off,
                    uses: plan.uses.get(&rule.kind).cloned().unwrap_or_default(),
                    declaration: declaration.clone(),
                }
            })
            .collect();
        rows.sort_by_key(|row| !row.new);
        Ok(Self {
            rows,
            place,
            time: None,
        })
    }

    pub fn decision(&self) -> Decision {
        let pick = |on: bool| {
            Permissions::new(
                self.rows
                    .iter()
                    .filter(|row| row.on == on)
                    .map(|row| row.declaration.rule.clone()),
            )
        };
        Decision {
            allowed: pick(true),
            blocked: pick(false),
        }
    }

    pub fn danger(&self) -> Danger {
        rate(&self.decision().allowed, &self.place)
    }

    /// What the script cannot do with the permissions that are on.
    pub fn out_of_reach(&self) -> Option<String> {
        out_of_reach(&self.decision().allowed, &self.place)
    }

    /// How dangerous one permission is on its own.
    pub fn level_of(&self, row: &Row) -> Level {
        rate(
            &Permissions::new([row.declaration.rule.clone()]),
            &self.place,
        )
        .level
    }

    pub fn toggle(&mut self, index: usize) {
        if let Some(row) = self.rows.get_mut(index) {
            row.on = !row.on;
        }
    }

    /// Whether the earlier answer still covers this run.
    ///
    /// The rating is part of the answer: `read args` was allowed for the files named then, and
    /// other files can be more sensitive. `hash` is the code that must be unchanged, or `None`
    /// for a script on this computer, which its owner may edit freely.
    pub fn is_answered_by(&self, before: Option<&Approval>, hash: Option<&str>) -> bool {
        before.is_some_and(|before| {
            hash.is_none_or(|hash| before.hash == hash)
                && self.rows.iter().all(|row| {
                    !row.new && (!row.on || before.decision.allowed.contains(&row.declaration.rule))
                })
                && self.danger().level <= before.level
        })
    }

    pub fn answer(&self, hash: &str) -> Approval {
        Approval {
            hash: hash.to_owned(),
            level: self.danger().level,
            decision: self.decision(),
        }
    }

    pub fn needs_question(&self) -> bool {
        self.danger().level > Level::Harmless
    }

    /// Where the person most likely wants to start.
    pub fn first_choice(&self) -> usize {
        let at = |wanted: fn(&Row) -> bool| self.rows.iter().position(wanted);
        at(|row| row.new)
            .or_else(|| at(|row| row.declaration.optional))
            .unwrap_or(0)
    }
}
