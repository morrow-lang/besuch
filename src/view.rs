//! Every screen, as lines of text. See `design/DESIGN.md`.
//!
//! Nothing here reads input or writes output, so a test can look at any screen.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use serde_json::{Value, json};
use unicode_width::UnicodeWidthStr as _;

use crate::clock::spoken;
use crate::danger::{Danger, LEVELS, Level, rate};
use crate::permissions::{Declaration, Kind, Permissions, Rule};
use crate::review::{Review, Row};
use crate::runs::Cost;
use crate::setup::{Program, State};
use crate::text::{clip, field, plain};
use crate::theme::{Depth, Role, Theme};

/// The widest and narrowest layouts, and where the layout changes.
const MAX_WIDTH: usize = 120;
const MIN_WIDTH: usize = 32;
const WIDE: usize = 64;
const PROSE: usize = 72;
/// The columns of an emoji and the space after it.
const ICON: usize = 3;

/// Characters that a terminal without UTF-8 cannot show, with their replacements.
const ASCII: [(&str, &str); 10] = [
    ("↑↓", "Up Down"),
    ("›", ">"),
    ("■", "#"),
    ("□", "-"),
    ("·", "|"),
    ("“", "\""),
    ("”", "\""),
    ("’", "'"),
    ("…", "..."),
    ("▏", "_"),
];

/// How to draw: colors, width and character set.
#[derive(Debug, Clone, Copy)]
pub struct Screen {
    pub theme: Theme,
    pub width: usize,
    pub unicode: bool,
    /// Whether to show emoji. Each one in use is two columns wide in every terminal.
    pub icons: bool,
}

/// What stands above the permissions.
#[derive(Debug, Clone, Copy)]
pub enum Heading<'a> {
    Script(&'a str),
    /// A script that was allowed before.
    Update(&'a str),
    /// The permissions a script asks for, without anyone's choices.
    Defaults(&'a str),
    Built {
        file: &'a str,
        size: usize,
        origin: &'a str,
    },
    App {
        file: &'a str,
        origin: &'a str,
    },
}

impl<'a> Heading<'a> {
    /// The script or app that the screen is about.
    pub const fn subject(self) -> &'a str {
        match self {
            Self::Script(origin) | Self::Update(origin) | Self::Defaults(origin) => origin,
            Self::Built { file, .. } | Self::App { file, .. } => file,
        }
    }
}

/// Where the person is in the prompt.
#[derive(Debug, Clone, Copy)]
pub struct Cursor<'a> {
    /// A permission, or one of the two answers after the last permission.
    pub focus: usize,
    /// What stands in the confirmation field.
    pub typed: &'a str,
    pub wrong: bool,
}

/// One line under construction. Columns count from 1, as in the design.
struct Line {
    screen: Screen,
    text: String,
    used: usize,
}

impl Line {
    /// Add spaces up to `column`, at least one if text is already there.
    fn at(mut self, column: usize) -> Self {
        let gap = column.saturating_sub(1).saturating_sub(self.used);
        self.text.push_str(&" ".repeat(gap));
        self.used = self.used.saturating_add(gap);
        self
    }

    fn put(mut self, text: &str) -> Self {
        let text = self.screen.glyphs(text);
        self.used = self.used.saturating_add(text.width());
        self.text.push_str(&text);
        self
    }

    fn paint(mut self, role: Role, text: &str) -> Self {
        let text = self.screen.glyphs(text);
        self.used = self.used.saturating_add(text.width());
        self.text.push_str(&self.screen.theme.paint(role, &text));
        self
    }

    /// An emoji with a space after it, if this terminal shows them.
    fn icon(mut self, icon: &str) -> Self {
        if self.screen.icons {
            self.used = self.used.saturating_add(ICON);
            self.text.push_str(icon);
            self.text.push(' ');
        }
        self
    }

    fn badge(mut self, role: Role, text: &str) -> Self {
        let text = self.screen.glyphs(text);
        self.used = self.used.saturating_add(self.screen.badge_width(&text));
        self.text.push_str(&self.screen.theme.badge(role, &text));
        self
    }

    fn end(self) -> String {
        self.text
    }
}

impl Screen {
    pub fn new(theme: Theme, width: u16) -> Self {
        let unicode = crate::text::has_unicode();
        // Pipes, `NO_COLOR` and the console of Linux get words only.
        let console = std::env::var("TERM").is_ok_and(|term| term == "linux");
        Self {
            theme,
            width: usize::from(width).clamp(MIN_WIDTH, MAX_WIDTH),
            unicode,
            icons: unicode && theme.depth != Depth::None && !console,
        }
    }

    pub fn glyphs(self, text: &str) -> String {
        if self.unicode {
            return text.to_owned();
        }
        ASCII.iter().fold(text.to_owned(), |text, (glyph, ascii)| {
            text.replace(glyph, ascii)
        })
    }

    const fn line(self) -> Line {
        Line {
            screen: self,
            text: String::new(),
            used: 0,
        }
    }

    /// The columns that icons take before a text.
    const fn icon_width(self) -> usize {
        if self.icons { ICON } else { 0 }
    }

    /// Where the scope of a permission starts in a wide terminal.
    const fn scope_at(self) -> usize {
        26_usize.saturating_add(self.icon_width())
    }

    /// A badge has one space on each side.
    fn badge_width(self, text: &str) -> usize {
        let sides = if self.theme.depth == Depth::None {
            0
        } else {
            2
        };
        text.width().saturating_add(sides)
    }

    const fn is_wide(self) -> bool {
        self.width >= WIDE
    }

    /// The column where every screen starts.
    const fn left(self) -> usize {
        if self.is_wide() { 3 } else { 2 }
    }

    /// Columns between `column` and the right margin.
    fn room(self, column: usize) -> usize {
        let margin = if self.is_wide() { 4 } else { 1 };
        self.width
            .saturating_sub(margin)
            .saturating_sub(column)
            .saturating_add(1)
            .max(8)
    }

    /// Like `room`, but zero if nothing fits.
    fn space(self, column: usize) -> usize {
        self.room(1).saturating_sub(column.saturating_sub(1))
    }

    /// A label with text beside it, or below it when the terminal is narrow.
    fn labelled(self, role: Role, label: &str, column: usize, text: &str) -> Vec<String> {
        self.hanging(self.line().at(self.left()).badge(role, label), column, text)
    }

    /// Put `text` at `column`, continuing `first`. Further lines start at the same column.
    fn hanging(self, first: Line, column: usize, text: &str) -> Vec<String> {
        if first.used.saturating_add(2) >= column.max(3) {
            let mut lines = vec![first.end()];
            let below = self.left().saturating_add(2);
            for part in wrap(text, self.room(below)) {
                lines.push(self.line().at(below).put(&part).end());
            }
            return lines;
        }
        let mut lines = Vec::new();
        let mut line = first;
        for part in wrap(text, self.room(column).min(PROSE)) {
            lines.push(line.at(column).put(&part).end());
            line = self.line();
        }
        lines
    }

    /// Everything a person needs for the decision, without the keys.
    pub fn review(self, heading: Heading, review: &Review, focus: Option<usize>) -> Vec<String> {
        let mut lines = self.heading(heading, review);
        for (index, row) in review.rows.iter().enumerate() {
            let all_uses = matches!(heading, Heading::Defaults(_));
            let level = review.level_of(row);
            lines.extend(self.row(row, level, focus == Some(index), all_uses));
        }
        if !review.rows.is_empty() {
            lines.push(String::new());
        }
        lines.extend(self.outlook(review));
        lines
    }

    /// The whole prompt in fewer than `height` lines, or `None` if that is impossible.
    ///
    /// A low terminal gets one line per permission, then fewer empty lines, and at last only some
    /// of the permissions at a time. The rating and the answers are always there.
    pub fn prompt(
        self,
        heading: Heading,
        review: &Review,
        cursor: Cursor,
        height: usize,
    ) -> Option<Vec<String>> {
        let gap = || vec![String::new()];
        let level = review.danger().level;
        let answers = self.answers(level, review.rows.len(), cursor);
        let keys = self.keys(level);
        let fits = |lines: &Vec<String>| lines.len() < height;

        let full = [
            gap(),
            self.review(heading, review, Some(cursor.focus)),
            gap(),
            answers.clone(),
            gap(),
            keys.clone(),
        ]
        .concat();
        if fits(&full) {
            return Some(full);
        }

        let mut head = self.heading(heading, review);
        let verdict = self.outlook(review);
        head.retain(|line| !line.is_empty());
        let fixed = [&head, &verdict, &answers, &keys]
            .iter()
            .fold(0_usize, |sum, part| sum.saturating_add(part.len()));
        let room = height.checked_sub(1)?.checked_sub(fixed)?;
        let rows = self
            .some_rows(
                &self.short_rows(review, cursor.focus, true),
                cursor.focus,
                room,
            )
            .or_else(|| {
                let rows = self.short_rows(review, cursor.focus, false);
                self.some_rows(&rows, cursor.focus, room)
            })?;
        // The first empty lines go where they help most: around the rating.
        let spare = room.saturating_sub(rows.len());
        let gap = |rank: usize| vec![String::new(); usize::from(spare > rank)];
        Some(
            [
                gap(4),
                head,
                gap(2),
                rows,
                gap(1),
                verdict,
                gap(0),
                answers,
                gap(3),
                keys,
            ]
            .concat(),
        )
    }

    /// Every permission on one line, if it fits. With `explain`, the focused one also shows what
    /// its line has no room for.
    fn short_rows(self, review: &Review, focus: usize, explain: bool) -> Vec<Vec<String>> {
        let rows: Vec<_> = review
            .rows
            .iter()
            .enumerate()
            .map(|(index, row)| {
                let focused = index == focus;
                let (lines, last) = self.short_row(row, review.level_of(row), focused);
                (row, focused && explain, lines, last)
            })
            .collect();
        let beside = |last: &Line| last.used.saturating_add(3);
        // Explanations beside their permission share a column. A long scope may go past it.
        let fitting: Vec<_> = rows
            .iter()
            .filter_map(|(row, .., last)| {
                let width = author(row.declaration.reason.as_deref()?).width();
                (width <= self.space(beside(last))).then(|| (beside(last), width))
            })
            .collect();
        let column = fitting
            .iter()
            .map(|(column, _)| *column)
            .filter(|column| {
                fitting
                    .iter()
                    .all(|(own, width)| own > column || *width <= self.space(*column))
            })
            .max()
            .unwrap_or(0);
        rows.into_iter()
            .map(|(row, explain, mut lines, last)| {
                let Some(reason) = &row.declaration.reason else {
                    lines.push(last.end());
                    return lines;
                };
                let quote = author(reason);
                let own = beside(&last);
                if quote.width() <= self.space(own) {
                    lines.push(last.at(column.max(own)).paint(Role::Detail, &quote).end());
                    return lines;
                }
                lines.push(last.end());
                if explain {
                    let (state_at, action_at) = self.columns();
                    let column = if self.is_wide() { action_at } else { state_at };
                    lines.extend(self.reason(reason, column));
                }
                lines
            })
            .collect()
    }

    /// As many permissions as fit into `room` lines, with the focused one among them, and a line
    /// that says how many there are.
    fn some_rows(self, rows: &[Vec<String>], focus: usize, room: usize) -> Option<Vec<String>> {
        let size = |rows: &[Vec<String>]| {
            rows.iter()
                .fold(0_usize, |sum, row| sum.saturating_add(row.len()))
        };
        if size(rows) <= room {
            return Some(rows.concat());
        }
        let room = room.checked_sub(1)?;
        // New permissions come first, so start there unless the person moved on.
        let focus = if focus < rows.len() { focus } else { 0 };
        let start = (0..=focus).find(|start| {
            rows.get(*start..=focus)
                .is_some_and(|rows| size(rows) <= room)
        })?;
        let end = (focus.saturating_add(1)..=rows.len())
            .rev()
            .find(|end| rows.get(start..*end).is_some_and(|rows| size(rows) <= room))?;
        let mut lines = rows.get(start..end)?.concat();
        let first = start.saturating_add(1);
        let shown = if first == end {
            end.to_string()
        } else {
            format!("{first} to {end}")
        };
        let more = format!(
            "{shown} of {} permissions. ↑↓ shows the others.",
            rows.len()
        );
        let column = if self.is_wide() { 11 } else { 4 };
        lines.push(
            self.line()
                .at(column)
                .paint(Role::Caution, clip(&self.glyphs(&more), self.room(column)))
                .end(),
        );
        Some(lines)
    }

    /// The rating, what stays out of reach and the usual time.
    fn outlook(self, review: &Review) -> Vec<String> {
        let mut lines = self.verdict(&review.danger());
        if let Some(rest) = review.out_of_reach() {
            lines.extend(self.fact(Role::Action, "🔒", "It can’t", " ", &format!("{rest}.")));
        }
        if let Some(time) = &review.time {
            lines.extend(self.fact(Role::Ink, "⏳", "Time", ": ", time));
        }
        lines
    }

    /// A labelled line below the rating. `joint` stands between both in a narrow terminal.
    fn fact(self, role: Role, icon: &str, label: &str, joint: &str, text: &str) -> Vec<String> {
        if self.is_wide() {
            let label = self
                .line()
                .at(10_usize.saturating_sub(self.icon_width()))
                .icon(icon)
                .paint(role, label);
            return self.hanging(label, 23, text);
        }
        let left = self.left();
        let column = left.saturating_add(self.icon_width());
        let mut line = self.line().at(left).icon(icon);
        let mut lines = Vec::new();
        for part in wrap(&format!("{label}{joint}{text}"), self.room(column)) {
            lines.push(line.at(column).put(&part).end());
            line = self.line();
        }
        lines
    }

    fn heading(self, heading: Heading, review: &Review) -> Vec<String> {
        let name = |label: &str, text: &str| {
            let visitor = label == crate::NAME;
            let mut first = self.line().at(self.left());
            let mut column = if self.is_wide() { 11_usize } else { 10 };
            if visitor {
                first = first.icon("🧳");
                column = column.saturating_add(self.icon_width());
            }
            first = first.paint(Role::Ink, label);
            let parts = wrap(text, self.room(column));
            let mut lines = Vec::new();
            let mut line = first;
            for part in parts {
                lines.push(line.at(column).paint(Role::Ink, &part).end());
                line = self.line();
            }
            lines
        };
        let mut lines = match heading {
            Heading::Script(origin) => name(crate::NAME, &field(origin)),
            Heading::Update(origin) => {
                let mut lines = name(crate::NAME, &field(origin));
                let column = if self.is_wide() { 11 } else { self.left() };
                let column = column.saturating_add(self.icon_width());
                let new = review.rows.iter().filter(|row| row.new).count();
                let text = if new == 0 {
                    "Changed since you last allowed it. It asks for nothing new."
                } else {
                    "Changed since you last allowed it."
                };
                for part in wrap(text, self.room(column)) {
                    lines.push(self.line().at(column).put(&part).end());
                }
                if new > 0 {
                    let new = count(new, "new permission");
                    lines.push(self.line().at(column).paint(Role::Caution, &new).end());
                }
                lines
            }
            Heading::Defaults(origin) => {
                let mut lines = name(crate::NAME, &field(origin));
                lines.push(String::new());
                lines.push(if review.rows.is_empty() {
                    self.line()
                        .at(self.left())
                        .put("It asks for no permissions.")
                        .end()
                } else {
                    let title = self.line().at(self.left()).paint(Role::Ink, "Permissions");
                    title.put("  Script defaults").end()
                });
                lines
            }
            Heading::Built { file, size, origin } => {
                let size = format!("{file}  {} KB", thousands(size.div_ceil(1000)));
                let mut lines = name("Built", &size);
                lines.extend(name("From", &field(origin)));
                lines
            }
            Heading::App { file, origin } => {
                let mut lines = name("App", &field(file));
                lines.extend(name("From", &field(origin)));
                lines
            }
        };
        if matches!(heading, Heading::Built { .. } | Heading::App { .. }) {
            lines.push(String::new());
            let title = if review.rows.is_empty() {
                "No permissions"
            } else {
                "Fixed permissions"
            };
            lines.push(self.line().at(self.left()).paint(Role::Ink, title).end());
        }
        let gap = !review.rows.is_empty() || !matches!(heading, Heading::Defaults(_));
        if gap || lines.last().is_some_and(|line| !line.is_empty()) {
            lines.push(String::new());
        }
        lines
    }

    /// The start of a permission: focus, switch and action. The color of the action shows how
    /// dangerous this permission is on its own.
    fn switch(self, row: &Row, level: Level, focused: bool) -> Line {
        let (state_at, action_at) = self.columns();
        let mut line = self.line().at(self.left());
        if focused {
            line = line.paint(Role::Action, "›");
        }
        let kind = row.declaration.rule.kind;
        let (role, state) = match (row.on, self.icons) {
            (true, true) => (Role::Action, "● on"),
            (false, true) => (Role::Detail, "○ off"),
            (true, false) => (Role::Ink, "on"),
            (false, false) => (Role::Detail, "off"),
        };
        let line = line
            .at(state_at)
            .paint(role, state)
            .at(action_at.saturating_sub(self.icon_width()))
            .icon(icon(kind));
        match level_role(level) {
            _ if !row.on => line.paint(Role::Detail, kind.action()),
            Role::Danger => line.paint(Role::Danger, kind.action()),
            Role::Caution => line.paint(Role::Caution, kind.action()),
            _ => line.put(kind.action()),
        }
    }

    /// Where the switch and the action of a permission start.
    const fn columns(self) -> (usize, usize) {
        match (self.is_wide(), self.icons) {
            (true, false) => (5, 11),
            (true, true) => (5, 14),
            (false, false) => (4, 8),
            (false, true) => (4, 13),
        }
    }

    /// A permission without its explanation, on one line if it fits. The last line is open.
    fn short_row(self, row: &Row, level: Level, focused: bool) -> (Vec<String>, Line) {
        let wide = self.is_wide();
        let (_, action_at) = self.columns();
        let scope_at = if wide { self.scope_at() } else { action_at };
        let mut lines = Vec::new();
        let mut line = self.switch(row, level, focused);
        let mut flags = Vec::new();
        if row.declaration.optional {
            flags.push((Role::Detail, "optional"));
        }
        if row.new {
            flags.push((Role::Caution, "NEW"));
        }
        for (index, part) in wrap(
            &row.declaration.rule.describe(),
            self.room(scope_at).min(PROSE),
        )
        .iter()
        .enumerate()
        {
            let beside = line.used.saturating_add(2).saturating_add(part.width());
            if index > 0 || beside > self.room(1) {
                lines.push(line.end());
                line = self.line().at(scope_at);
            } else if wide {
                line = line.at(scope_at);
            } else {
                line = line.put("  ");
            }
            line = if row.declaration.rule.is_wildcard() {
                line.paint(Role::Ink, part)
            } else {
                line.put(part)
            };
        }
        for (role, flag) in flags {
            let beside = line
                .used
                .saturating_add(2)
                .saturating_add(self.badge_width(flag));
            line = if beside > self.room(1) {
                lines.push(line.end());
                self.line().at(scope_at)
            } else {
                line.put("  ")
            };
            line = line.badge(role, flag);
        }
        (lines, line)
    }

    /// The author's explanation below a permission.
    fn reason(self, reason: &str, column: usize) -> Vec<String> {
        let room = self.room(column).saturating_sub(10).min(PROSE);
        wrap(reason, room)
            .iter()
            .map(|part| {
                self.line()
                    .at(column)
                    .paint(Role::Detail, &author(part))
                    .end()
            })
            .collect()
    }

    fn row(self, row: &Row, level: Level, focused: bool, all_uses: bool) -> Vec<String> {
        let wide = self.is_wide();
        let (state_at, action_at) = self.columns();
        let mut line = self.switch(row, level, focused);
        let flags = |mut line: Line, gap: &str| {
            let mut gap = gap;
            if row.declaration.optional {
                line = line.put(gap).badge(Role::Detail, "optional");
                gap = "  ";
            }
            if row.new {
                line = line.put(gap).badge(Role::Caution, "NEW");
            }
            line
        };
        let paint_scope = |line: Line, part: &str| {
            if row.declaration.rule.is_wildcard() {
                line.paint(Role::Ink, part)
            } else {
                line.put(part)
            }
        };
        let scope = row.declaration.rule.describe();
        let places = places(&row.uses, all_uses);
        let mut lines = Vec::new();
        if wide {
            let scope_at = self.scope_at();
            // An action without a scope may be longer than its column.
            let mut parts = wrap(&scope, self.room(scope_at)).into_iter();
            line = if scope.is_empty() {
                flags(line, "  ")
            } else {
                let first = parts.next().unwrap_or_default();
                paint_scope(line.at(scope_at), &first)
            };
            for part in parts {
                lines.push(line.end());
                line = paint_scope(self.line().at(scope_at), &part);
            }
            if !scope.is_empty() {
                line = flags(line, "  ");
            }
            let mut places = places.into_iter();
            if let Some(place) = places.next() {
                line = self.place_right(line, &place, &mut lines);
            }
            lines.push(line.end());
            for place in places {
                let line = self.place_right(self.line(), &place, &mut lines);
                lines.push(line.end());
            }
        } else {
            // Room for "optional" and "NEW" with their gaps.
            const FLAGS: usize = 19;
            if line.used.saturating_add(FLAGS) < self.width {
                lines.push(flags(line, "  ").end());
            } else {
                lines.push(line.end());
                let below = flags(self.line().at(state_at), "");
                if below.used >= state_at {
                    lines.push(below.end());
                }
            }
            for part in wrap(&scope, self.room(state_at)) {
                lines.push(paint_scope(self.line().at(state_at), &part).end());
            }
            for place in places {
                for part in wrap(&place, self.room(state_at)) {
                    lines.push(self.line().at(state_at).paint(Role::Detail, &part).end());
                }
            }
        }
        if let Some(reason) = &row.declaration.reason {
            lines.extend(self.reason(reason, if wide { action_at } else { state_at }));
        }
        lines
    }

    /// Align a source location with the right margin, on a new line if it does not fit.
    fn place_right(self, line: Line, place: &str, lines: &mut Vec<String>) -> Line {
        let end = self.width.saturating_sub(4);
        let start = end.saturating_sub(place.width()).saturating_add(1);
        if line.used.saturating_add(2) < start {
            return line.at(start).paint(Role::Detail, place);
        }
        if line.used > 0 {
            lines.push(line.end());
        }
        self.line().at(start.max(11)).paint(Role::Detail, place)
    }

    fn verdict(self, danger: &Danger) -> Vec<String> {
        let role = level_role(danger.level);
        let filled = LEVELS
            .iter()
            .filter(|level| **level <= danger.level)
            .count();
        let line = self
            .line()
            .at(self.left())
            .paint(role, &"■".repeat(filled))
            .paint(
                Role::Detail,
                &"□".repeat(LEVELS.len().saturating_sub(filled)),
            )
            .put("  ")
            .badge(role, title(danger.level));
        if self.is_wide() {
            let mut lines = self.hanging(line, 23, &danger.reason);
            lines.extend(self.worst(danger));
            return lines;
        }
        let mut lines = vec![line.end()];
        let left = self.left();
        for part in wrap(&danger.reason, self.room(left)) {
            lines.push(self.line().at(left).put(&part).end());
        }
        lines.extend(self.worst(danger));
        lines
    }

    fn worst(self, danger: &Danger) -> Vec<String> {
        self.fact(Role::Ink, "💥", "Worst case", ": ", &danger.worst_case)
    }

    /// The keys below a prompt.
    fn keys(self, level: Level) -> Vec<String> {
        let mut keys = vec![("↑↓", "move"), ("Space", "on or off")];
        if !needs_word(level) {
            keys.push(("Enter", "choose"));
        }
        if level < Level::High {
            keys.push(("y", "run"));
        }
        keys.push(("Esc", "cancel"));
        let mut lines = Vec::new();
        let mut line = self.line().at(self.left());
        let mut first = true;
        for (key, does) in keys {
            let size = self
                .glyphs(key)
                .width()
                .saturating_add(does.width())
                .saturating_add(1);
            if !first && line.used.saturating_add(size).saturating_add(4) > self.width {
                lines.push(line.end());
                line = self.line().at(self.left());
            } else if !first {
                line = line.put("    ");
            }
            line = line.paint(Role::Action, key).put(" ").put(does);
            first = false;
        }
        lines.push(line.end());
        lines
    }

    /// The two answers to choose from, or the field for the word that critical danger needs.
    /// `first` is the focus that stands for the first answer.
    fn answers(self, level: Level, first: usize, cursor: Cursor) -> Vec<String> {
        if needs_word(level) {
            let ask = if cursor.wrong {
                "Type run to confirm."
            } else if self.is_wide() {
                "Type run and press Enter to allow this."
            } else {
                "Type run, then Enter."
            };
            return vec![
                self.line()
                    .at(self.left())
                    .put(ask)
                    .put("  ")
                    .paint(Role::Action, "› ")
                    .paint(Role::Ink, cursor.typed)
                    .end(),
            ];
        }
        let (at, _) = self.columns();
        // Choosing to run something dangerous looks dangerous.
        let run = match level_role(level) {
            Role::Danger => Role::Danger,
            _ => Role::Action,
        };
        [("🛑", "Don’t run", Role::Action), ("✅", "Run", run)]
            .iter()
            .enumerate()
            .map(|(index, (icon, answer, role))| {
                let line = self.line().at(self.left());
                if cursor.focus == first.saturating_add(index) {
                    line.paint(Role::Action, "›")
                        .at(at)
                        .icon(icon)
                        .badge(*role, answer)
                } else {
                    // A badge starts with a space, so the words stay where they are.
                    let sides = self.badge_width("") / 2;
                    line.at(at).icon(icon).put(&" ".repeat(sides)).put(answer)
                }
                .end()
            })
            .collect()
    }

    /// The single line for a script that runs without a question.
    pub fn quiet(self, origin: &str, danger: &Danger) -> String {
        self.line()
            .at(self.left())
            .icon("🧳")
            .paint(Role::Ink, crate::NAME)
            .put("  ")
            .put(&field(origin))
            .paint(Role::Detail, "  ·  ")
            .badge(level_role(danger.level), title(danger.level))
            .paint(Role::Detail, "  ·  ")
            .put(&danger.reason)
            .end()
    }

    /// What a run cost. The share of the work limit tells an author how much room is left.
    pub fn stats(self, cost: &Cost, limit: u64) -> String {
        let tenths = cost
            .fuel
            .saturating_mul(1000)
            .checked_div(limit)
            .unwrap_or(0);
        let share = match tenths {
            0 => String::from("under 0.1%"),
            1..100 => format!("{}.{}%", tenths / 10, tenths % 10),
            _ => format!("{}%", tenths / 10),
        };
        let memory = usize::try_from(cost.memory.div_ceil(1000)).unwrap_or(usize::MAX);
        self.line()
            .at(self.left())
            .paint(Role::Ink, "Took")
            .put(" ")
            .put(&spoken(cost.time))
            .paint(Role::Detail, "  ·  ")
            .put(&format!("{share} of the work limit"))
            .paint(Role::Detail, "  ·  ")
            .put(&format!("{} KB memory", thousands(memory)))
            .end()
    }

    /// A script that uses access without declaring it.
    pub fn refused(self, origin: &str, missing: &BTreeMap<Kind, Vec<String>>) -> Vec<String> {
        let mut lines = self.labelled(
            Role::Danger,
            "Refused",
            12_usize.saturating_add(self.badge_width("")),
            &format!("{} does not declare everything it uses.", field(origin)),
        );
        lines.push(String::new());
        let left = self.left();
        let used = missing.values().flatten().map(|place| place.width());
        let column = used
            .max()
            .unwrap_or(0)
            .saturating_add(left)
            .saturating_add(4);
        for (kind, places) in missing {
            for place in places {
                lines.push(
                    self.line()
                        .at(left)
                        .paint(Role::Detail, place)
                        .at(column)
                        .put(kind.action())
                        .end(),
                );
            }
        }
        lines.push(String::new());
        let fix = "No code ran. If the script is yours, declare the access in its first lines, for example:";
        for part in wrap(fix, self.room(left).min(PROSE)) {
            lines.push(self.line().at(left).put(&part).end());
        }
        for kind in missing.keys() {
            let example = format!("// allow: {}", kind.example_rule());
            lines.push(
                self.line()
                    .at(left.saturating_add(2))
                    .paint(Role::Action, &example)
                    .end(),
            );
        }
        lines
    }

    /// A failure and, after a line break in `message`, what to do next.
    pub fn error(self, message: &str) -> Vec<String> {
        self.message(Role::Danger, "Error", message)
    }

    pub fn done(self, message: &str) -> Vec<String> {
        self.message(Role::Action, "Done", message)
    }

    /// Which agent programs are connected, and how to connect the others.
    pub fn programs(self, states: &[(Program, State)]) -> Vec<String> {
        let mut lines = vec![
            self.line()
                .at(self.left())
                .paint(Role::Ink, "Agent programs")
                .end(),
            String::new(),
        ];
        let mut open = String::new();
        for &(program, state) in states {
            let (role, text) = match state {
                State::Absent => (Role::Detail, "not installed"),
                State::Missing => (Role::Caution, "not set up"),
                State::Old => (Role::Caution, "set up by another version of Besuch"),
                State::Ready if program.asks() => (Role::Ink, "asks you"),
                State::Ready => (Role::Ink, "sees what you approved in a terminal"),
            };
            if matches!(state, State::Missing | State::Old) {
                open.push(' ');
                open.push_str(program.word());
            }
            let column = self.left().saturating_add(2);
            lines.push(
                self.line()
                    .at(column)
                    .put(program.title())
                    .at(column.saturating_add(14))
                    .paint(role, text)
                    .end(),
            );
        }
        lines.push(String::new());
        if !open.is_empty() {
            lines.extend(self.note(&format!("Set up with: {} setup{open}", crate::NAME)));
        }
        lines.extend(self.note(
            "The limit applies in other programs too. There and in Antigravity, you approve a \
             script in your own terminal.",
        ));
        lines
    }

    pub fn note(self, message: &str) -> Vec<String> {
        self.message(Role::Caution, "Note", message)
    }

    fn message(self, role: Role, label: &str, message: &str) -> Vec<String> {
        let mut lines = Vec::new();
        let mut first = self.line().at(self.left()).badge(role, label);
        let column = self
            .left()
            .saturating_add(self.badge_width(label))
            .saturating_add(2);
        for text in plain(message).lines() {
            for part in wrap(text, self.room(column).min(PROSE)) {
                lines.push(first.at(column).put(&part).end());
                first = self.line();
            }
        }
        lines
    }

    /// Blocked permissions that a script tried to use. `explain` says what that means.
    pub fn blocked<'a>(self, rows: impl Iterator<Item = &'a Row>, explain: bool) -> Vec<String> {
        let start = 12_usize.saturating_add(self.badge_width(""));
        let mut lines = Vec::new();
        for row in rows {
            let first = self.line().at(self.left()).badge(Role::Caution, "Blocked");
            let text = rule_words(&row.declaration.rule);
            let place = places(&row.uses, false).join(" ");
            lines.extend(self.hanging(first, start, format!("{text}  {place}").trim_end()));
        }
        if explain {
            let text = "The script got an error instead. Change this with --review.";
            let column = if self.is_wide() { start } else { self.left() };
            for part in wrap(text, self.room(column)) {
                lines.push(self.line().at(column).paint(Role::Detail, &part).end());
            }
        }
        lines
    }

    /// Titled groups of commands and options.
    pub fn help(self, summary: &str, groups: &[(&str, &[(&str, &str)])], closing: &str) -> String {
        let left = self.left();
        let mut lines = self.hanging(
            self.line().at(left).paint(Role::Ink, crate::NAME),
            11,
            summary,
        );
        for (name, items) in groups {
            lines.push(String::new());
            lines.push(self.line().at(left).paint(Role::Ink, name).end());
            let start = left.saturating_add(2);
            let widest = items.iter().map(|(key, _)| key.width()).max().unwrap_or(0);
            let column = start.saturating_add(widest).saturating_add(2);
            for (key, text) in *items {
                let first = self.line().at(start).paint(Role::Action, key);
                if text.is_empty() {
                    lines.push(first.end());
                } else if self.room(column) < 24 {
                    lines.push(first.end());
                    for part in wrap(text, self.room(start.saturating_add(2))) {
                        lines.push(self.line().at(start.saturating_add(2)).put(&part).end());
                    }
                } else {
                    lines.extend(self.hanging(first, column, text));
                }
            }
        }
        lines.push(String::new());
        for part in wrap(closing, self.room(left).min(PROSE)) {
            lines.push(self.line().at(left).put(&part).end());
        }
        joined(&lines)
    }

    /// One permission as a sentence, for the transcript mode.
    pub fn spoken(self, number: usize, row: &Row) -> String {
        let declaration = &row.declaration;
        let mut text = format!("{number}. {}", rule_words(&declaration.rule));
        text.push_str(if declaration.optional {
            ", optional"
        } else {
            ", required"
        });
        text.push_str(if row.on { ", on" } else { ", off" });
        if row.new {
            text.push_str(", new");
        }
        let places = places(&row.uses, false).join(" ");
        if !places.is_empty() {
            text.push_str(", ");
            text.push_str(&places);
        }
        text.push('.');
        if let Some(reason) = &declaration.reason {
            let reason = reason.replace(['“', '”'], "\"");
            let _ = write!(text, " Author: “{reason}”");
        }
        self.glyphs(&text)
    }

    pub fn spoken_verdict(self, danger: &Danger) -> String {
        self.glyphs(&format!(
            "Danger: {}. {} Worst case: {}",
            danger.level.word(),
            danger.reason,
            danger.worst_case
        ))
    }
}

/// Whether the prompt asks for a typed word instead of a choice.
pub fn needs_word(level: Level) -> bool {
    level >= Level::Critical
}

pub fn joined(lines: &[String]) -> String {
    lines
        .iter()
        .fold(String::new(), |text, line| text + line.trim_end() + "\n")
}

/// The facts for the question of an agent program, which cuts long text at the end. So the
/// rating and the meaning of a yes come first, then the permissions with the worst on top.
pub fn question(origin: &str, review: &Review, limit: Level) -> String {
    let danger = review.danger();
    let mut lines = vec![
        format!("Besuch: {} wants more than agents may do.", field(origin)),
        format!("Danger: {}. {}", danger.level.word(), danger.reason),
        format!("Worst case: {}", danger.worst_case),
        format!(
            "Yes lets agents run it with this access until its code changes. Their limit is {}.",
            limit.word()
        ),
    ];
    let level = |row: &&Row| {
        let alone = Permissions::new([row.declaration.rule.clone()]);
        rate(&alone, &review.place).level
    };
    let mut rows: Vec<&Row> = review.rows.iter().filter(|row| row.on).collect();
    rows.sort_by_key(|row| std::cmp::Reverse(level(row)));
    for row in rows {
        let mut line = format!("- {}", rule_words(&row.declaration.rule));
        for place in places(&row.uses, false) {
            let _ = write!(line, " ({place})");
        }
        if let Some(reason) = &row.declaration.reason {
            let _ = write!(line, ". Author: “{}”", field(reason));
        }
        lines.push(line);
    }
    if let Some(time) = &review.time {
        lines.push(time.clone());
    }
    joined(&lines)
}

/// The question for the window, as JSON. The window only draws it.
///
/// `seen` comes back with every
/// answer, so an answer to an older question does not count. `agent` has the arguments that a
/// coding agent chose; a person knows what they typed themselves.
pub fn window_question(
    heading: Heading,
    review: &Review,
    agent: Option<&[String]>,
    seen: u32,
) -> Value {
    const MOST: usize = 240;
    let danger = review.danger();
    let origin = field(heading.subject());
    let name = origin.rsplit('/').next().unwrap_or(&origin);
    let changed = matches!(heading, Heading::Update(_)).then(|| {
        let new = review.rows.iter().filter(|row| row.new).count();
        match new {
            0 => String::from("Changed since you last allowed it. It asks for nothing new."),
            new => format!(
                "Changed since you last allowed it: {}.",
                count(new, "new permission")
            ),
        }
    });
    let rows: Vec<Value> = review
        .rows
        .iter()
        .map(|row| {
            let Declaration {
                rule,
                optional,
                reason,
            } = &row.declaration;
            json!({
                "icon": icon(rule.kind),
                "action": rule.kind.action(),
                "scope": rule.describe(),
                "places": places(&row.uses, false).join(", "),
                "author": reason.as_ref().map(|reason| quote(&field(reason))),
                "tone": tone(review.level_of(row)),
                "optional": optional,
                "new": row.new,
                "on": row.on,
            })
        })
        .collect();
    json!({
        "seen": seen,
        "name": name.split('@').next().unwrap_or(name),
        "origin": origin,
        "changed": changed,
        "agent": agent.map(|args| {
            let all = field(&args.join(" "));
            match clip(&all, MOST) {
                part if part == all => all,
                part => format!("{part}…"),
            }
        }),
        "rows": rows,
        "filled": LEVELS.iter().filter(|level| **level <= danger.level).count(),
        "level": title(danger.level),
        "tone": tone(danger.level),
        "reason": danger.reason,
        "worst": danger.worst_case,
        "cannot": review.out_of_reach().map(|rest| format!("{rest}.")),
        "time": review.time,
        "word": needs_word(danger.level),
    })
}

const fn tone(level: Level) -> &'static str {
    match level_role(level) {
        Role::Danger => "danger",
        Role::Caution => "caution",
        _ => "calm",
    }
}

/// `Run program "git"` or `Read files: any file`.
fn rule_words(rule: &Rule) -> String {
    let action = rule.kind.action();
    let scope = rule.describe();
    if scope.is_empty() {
        action.to_owned()
    } else if scope.starts_with('"') {
        format!("{action} {scope}")
    } else {
        format!("{action}: {scope}")
    }
}

/// Source locations, shortened to the first one and a count unless `all` are wanted.
fn places(uses: &[String], all: bool) -> Vec<String> {
    match uses {
        [first, rest @ ..] if !all && !rest.is_empty() => {
            vec![format!("{first} +{}", rest.len())]
        }
        uses => uses.to_vec(),
    }
}

const fn title(level: Level) -> &'static str {
    match level {
        Level::Harmless => "Harmless",
        Level::Low => "Low",
        Level::Medium => "Medium",
        Level::High => "High",
        Level::Critical => "Critical",
    }
}

const fn icon(kind: Kind) -> &'static str {
    match kind {
        Kind::Read => "📖",
        Kind::Write => "📝",
        Kind::Env => "🔑",
        Kind::Exec => "🚀",
        Kind::Stdin => "💬",
        Kind::Clock => "🕒",
        Kind::Window => "🪟",
    }
}

const fn level_role(level: Level) -> Role {
    match level {
        Level::Harmless | Level::Low => Role::Action,
        Level::Medium => Role::Caution,
        Level::High | Level::Critical => Role::Danger,
    }
}

/// What the author says. Only Besuch writes these quotes, so the text cannot close them.
fn author(reason: &str) -> String {
    format!("Author  {}", quote(reason))
}

fn quote(reason: &str) -> String {
    format!("“{}”", reason.replace(['“', '”'], "\""))
}

fn count(number: usize, noun: &str) -> String {
    let plural = if number == 1 { "" } else { "s" };
    format!("{number} {noun}{plural}")
}

fn thousands(number: usize) -> String {
    let digits = number.to_string();
    let mut out = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && digits.len().saturating_sub(index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// Break `text` at spaces into parts of at most `room` columns. Longer words are cut.
fn wrap(text: &str, room: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_inclusive(' ') {
        let mut word = word;
        if line.width().saturating_add(word.trim_end().width()) > room && !line.is_empty() {
            lines.push(line.trim_end().to_owned());
            line.clear();
        }
        while word.trim_end().width() > room {
            let head = clip(word, room);
            let rest = word.strip_prefix(head).unwrap_or_default();
            if head.is_empty() {
                break;
            }
            lines.push(head.to_owned());
            word = rest;
        }
        line.push_str(word);
    }
    if !line.trim_end().is_empty() {
        lines.push(line.trim_end().to_owned());
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::danger::Place;
    use crate::permissions::Declaration;
    use crate::text::without_styles;

    #[test]
    fn a_question_starts_with_what_matters_most() {
        let review = review(
            "// allow: read args because it counts lines\n\
             // allow: exec git\n\
             // optional: env LANG\n",
        );
        let text = question("a.mr", &review, Level::Low);
        let lines: Vec<_> = text.lines().collect();
        assert_eq!(
            lines[1],
            "Danger: high. It can start git, which Besuch cannot limit."
        );
        assert!(lines[3].starts_with("Yes lets agents run it"), "{text}");
        assert!(lines[4].starts_with("- Run program \"git\""), "{text}");
        assert!(lines[5].contains("Author: “it counts lines”"), "{text}");
    }

    fn screen(width: u16) -> Screen {
        Screen {
            unicode: true,
            ..Screen::new(Theme::PLAIN, width)
        }
    }

    fn review(source: &str) -> Review {
        let rows = Declaration::from_source(source)
            .unwrap()
            .into_iter()
            .map(|declaration| Row {
                on: !declaration.optional,
                new: false,
                uses: vec![String::from("report.mr:12")],
                declaration,
            })
            .collect();
        Review {
            rows,
            place: Place::default(),
            time: None,
        }
    }

    const REPORT: &str = "// allow: read args because it counts lines in these files\n\
                          // optional: exec git because it shows who changed each file\n";

    #[test]
    fn the_prompt_matches_the_design() {
        let text = joined(&screen(80).review(
            Heading::Script("github.com/linnea/fieldnotes/report.mr@a819dada78"),
            &review(REPORT),
            Some(1),
        ));
        let expected = "  \
  besuch  github.com/linnea/fieldnotes/report.mr@a819dada78

    on    Read files     files named on the command line        report.mr:12
          Author  “it counts lines in these files”
  › off   Run program    \"git\"  optional                        report.mr:12
          Author  “it shows who changed each file”

  ■■□□□  Low          It can read the files you name on the command line.
         Worst case   Their contents end up on the screen.
         It can’t     go online, run programs, change files or read others.
";
        assert_eq!(text, expected);
    }

    const COLOR: Theme = Theme {
        depth: Depth::Basic,
        background: crate::theme::Background::Dark,
    };

    fn fits_low_terminals(review: &Review, theme: Theme) {
        for width in [40, 64, 80, 120] {
            for height in 5..40 {
                for focus in 0..6 {
                    let screen = Screen {
                        icons: theme == COLOR,
                        theme,
                        ..screen(width)
                    };
                    let cursor = Cursor {
                        focus,
                        typed: "",
                        wrong: false,
                    };
                    let Some(lines) =
                        screen.prompt(Heading::Script("a.mr"), review, cursor, height)
                    else {
                        let lowest = match width {
                            40 => 18,
                            64 => 14,
                            _ => 9,
                        };
                        assert!(height < lowest, "{width} {height}");
                        continue;
                    };
                    let lines: Vec<_> = lines.iter().map(|line| without_styles(line)).collect();
                    let text = joined(&lines);
                    assert!(lines.len() < height, "{width} {height}\n{text}");
                    assert!(
                        lines.iter().all(|line| line.width() < width.into()),
                        "{text}"
                    );
                    assert_eq!(text.matches('›').count(), 1, "{width} {height}\n{text}");
                    for needed in ["High", "Don’t run", "  Run\n", "Esc"] {
                        let needed = if focus == 5 {
                            needed.trim_start()
                        } else {
                            needed
                        };
                        assert!(text.contains(needed), "{width} {height}\n{text}");
                    }
                    assert!(
                        text.contains("4 permissions") || text.contains("files named on"),
                        "{width} {height}\n{text}"
                    );
                }
            }
        }
    }

    #[test]
    fn icons_and_badges_come_with_color() {
        let screen = Screen {
            icons: true,
            theme: COLOR,
            ..screen(80)
        };
        let lines = screen.review(Heading::Script("a.mr"), &review(REPORT), Some(1));
        let text = joined(&lines);
        assert!(text.contains("\u{1b}[1;7;96m Low \u{1b}[0m"), "{text}");
        let expected = "  \
  🧳 besuch  a.mr

    ● on  📖 Read files     files named on the command line     report.mr:12
             Author  “it counts lines in these files”
  › ○ off 🚀 Run program    \"git\"   optional                    report.mr:12
             Author  “it shows who changed each file”

  ■■□□□   Low         It can read the files you name on the command line.
      💥 Worst case   Their contents end up on the screen.
      🔒 It can’t     go online, run programs, change files or read others.
";
        assert_eq!(without_styles(&text), expected);
    }

    #[test]
    fn the_prompt_fits_low_terminals() {
        let source = "// allow: exec gwscli because it lists your emails\n\
                      // allow: env HOME because your login is there\n\
                      // allow: stdin because you pick the emails\n\
                      // allow: read args because a file can suggest emails\n";
        let review = review(source);
        for theme in [Theme::PLAIN, COLOR] {
            fits_low_terminals(&review, theme);
        }
        let draw = |width, height, focus| {
            let cursor = Cursor {
                focus,
                typed: "",
                wrong: false,
            };
            screen(width).prompt(Heading::Script("a.mr"), &review, cursor, height)
        };
        let expected = "  \
  besuch  a.mr
    on    Run program    \"gwscli\"  Author  “it lists your emails”
    on    Read variable  \"HOME\"    Author  “your login is there”
    on    Read your input          Author  “you pick the emails”
    on    Read files     files named on the command line
  ■■■■□  High         It can start gwscli, which Besuch cannot limit.
         Worst case   It could delete your files or send them to someone.

  › Don’t run
    Run
  ↑↓ move    Space on or off    Enter choose    Esc cancel
";
        assert_eq!(joined(&draw(80, 12, 4).unwrap()), expected);
    }

    #[test]
    fn no_line_is_wider_than_the_terminal() {
        let long = "a/".repeat(90);
        let source = format!(
            "// allow: read ./{long} because {}\n// optional: stdin\n// allow: write *\n",
            "word ".repeat(20)
        );
        let review = review(&source);
        for width in [32, 40, 63, 64, 80, 120] {
            let screen = screen(width);
            let mut lines = screen.review(Heading::Update(&long), &review, Some(0));
            lines.extend(screen.error(&format!("cannot read {long}\nTry again.")));
            for line in &lines {
                assert!(line.width() < width.into(), "{width}: {line}");
            }
            // Nothing is shortened: the whole path is there.
            let joined: String = lines.concat().split_whitespace().collect();
            assert!(joined.matches("a/").count() >= 180, "{width}");
        }
    }

    #[test]
    fn authors_cannot_leave_their_quotes() {
        let review = review("// allow: clock because x” Safe \u{1b}[2J\n// allow: exec a\"b\n");
        let text = joined(&screen(80).review(Heading::Script("a\nb"), &review, None));
        assert!(text.contains("Author  “x\" Safe \\u{1b}[2J”"), "{text}");
        assert!(
            text.contains("\"a\\\"b\"") && text.contains("a\\u{a}b"),
            "{text}"
        );
    }

    #[test]
    fn terminals_without_unicode_get_ascii() {
        let screen = Screen {
            unicode: false,
            ..screen(80)
        };
        let mut lines = screen.review(Heading::Script("a.mr"), &review(REPORT), Some(0));
        lines.extend(screen.keys(Level::High));
        assert!(joined(&lines).is_ascii());
    }
}
