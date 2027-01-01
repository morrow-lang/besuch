//! What is on the board and what a person did to it. Knows nothing about drawing.

use std::collections::{HashMap, VecDeque};

use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Clone, Debug, Default, Deserialize)]
pub struct View {
    pub title: String,
    pub note: String,
    pub columns: Vec<Column>,
    pub detail: Option<Detail>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Column {
    pub name: String,
    pub hint: String,
    pub cards: Vec<Card>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Card {
    pub id: String,
    pub title: String,
    pub who: String,
    pub when: String,
    pub label: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Detail {
    pub card: String,
    pub title: String,
    pub body: String,
    pub facts: Vec<Fact>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Fact {
    pub key: String,
    pub value: String,
}

/// A card in the person's hand, and the gap where it would land.
pub struct Drag {
    pub id: String,
    pub size: [f32; 2],
    pub grab: [f32; 2],
    pub at: [f32; 2],
    pub column: usize,
    pub index: usize,
    /// The pointer moved far enough that this is not a click.
    pub moving: bool,
}

#[derive(Default)]
pub struct Board {
    pub view: View,
    pub picked: Option<String>,
    pub opened: Option<String>,
    pub drag: Option<Drag>,
    pub said: String,
    /// Events for the script.
    pub events: VecDeque<Value>,
    /// Events the script has not answered yet.
    waiting: usize,
    late: Option<View>,
    undo: Vec<(String, usize, usize)>,
    /// Where lanes and cards are, in window points.
    pub lanes: HashMap<usize, [f32; 4]>,
    pub cards: HashMap<String, [f32; 4]>,
}

impl Board {
    pub fn new(view: View) -> Self {
        let picked = view.columns.iter().flat_map(|c| &c.cards).next();
        Self {
            picked: picked.map(|c| c.id.clone()),
            view,
            ..Self::default()
        }
    }

    /// A view that answers an older event would take back what the person did since.
    pub fn receive(&mut self, view: View) {
        self.waiting = self.waiting.saturating_sub(1);
        if self.drag.is_some() {
            self.late = Some(view);
        } else if self.waiting == 0 {
            self.view = view;
        }
    }

    fn send(&mut self, event: Value) {
        self.waiting += 1;
        self.events.push_back(event);
    }

    pub fn find(&self, id: &str) -> Option<(usize, usize)> {
        self.view
            .columns
            .iter()
            .enumerate()
            .find_map(|(at, column)| {
                column
                    .cards
                    .iter()
                    .position(|card| card.id == id)
                    .map(|index| (at, index))
            })
    }

    pub fn card(&self, id: &str) -> Option<&Card> {
        self.find(id)
            .map(|(column, index)| &self.view.columns[column].cards[index])
    }

    pub fn open(&mut self, id: &str) {
        self.picked = Some(id.to_owned());
        if self.opened.as_deref() == Some(id) {
            return;
        }
        self.opened = Some(id.to_owned());
        if self
            .view
            .detail
            .as_ref()
            .is_none_or(|detail| detail.card != id)
        {
            self.send(json!({"event": "opened", "card": id}));
        }
    }

    pub fn shut(&mut self) {
        if self.opened.take().is_some() {
            self.send(json!({"event": "shut"}));
        }
    }

    fn put(&mut self, id: &str, column: usize, index: usize) {
        let Some((from, at)) = self.find(id) else {
            return;
        };
        let card = self.view.columns[from].cards.remove(at);
        let moved = from != column;
        let target = &mut self.view.columns[column];
        if moved {
            self.said = format!("Moved to {}: {}", target.name, card.title);
        }
        target.cards.insert(index.min(target.cards.len()), card);
        let event = json!({"event": "moved", "card": id, "column": target.name, "position": index});
        self.send(event);
    }

    pub fn send_to(&mut self, id: &str, column: usize) {
        let Some((from, at)) = self.find(id) else {
            return;
        };
        if column >= self.view.columns.len() || (from, at) == (column, 0) {
            return;
        }
        self.undo.push((id.to_owned(), from, at));
        self.put(id, column, 0);
        if from == column {
            return;
        }
        // Sorting continues with the next card of the same column.
        let rest = &self.view.columns[from].cards;
        let next = rest
            .get(at)
            .or(rest.last())
            .map_or(id.to_owned(), |card| card.id.clone());
        if self.opened.as_deref() == Some(id) && next != id {
            self.open(&next);
        } else {
            self.picked = Some(next);
        }
    }

    pub fn undo(&mut self) {
        if let Some((id, column, index)) = self.undo.pop() {
            self.put(&id, column, index);
            self.picked = Some(id);
        }
    }

    pub fn step(&mut self, across: isize, down: isize) {
        let columns = &self.view.columns;
        let Some((mut column, mut index)) = self.picked.as_ref().and_then(|id| self.find(id))
        else {
            self.picked = columns
                .iter()
                .flat_map(|c| &c.cards)
                .next()
                .map(|c| c.id.clone());
            return;
        };
        if down != 0 {
            let Some(next) = index.checked_add_signed(down) else {
                return;
            };
            index = next;
        } else {
            loop {
                let Some(next) = column.checked_add_signed(across) else {
                    return;
                };
                column = next;
                let Some(lane) = columns.get(column) else {
                    return;
                };
                if !lane.cards.is_empty() {
                    index = index.min(lane.cards.len() - 1);
                    break;
                }
            }
        }
        let Some(id) = columns[column].cards.get(index).map(|card| card.id.clone()) else {
            return;
        };
        if self.opened.is_some() {
            self.open(&id)
        } else {
            self.picked = Some(id)
        }
    }

    pub fn press(&mut self, x: f32, y: f32) {
        let hit = self
            .view
            .columns
            .iter()
            .flat_map(|c| &c.cards)
            .find_map(|card| {
                let rect = self.cards.get(&card.id)?;
                inside(rect, x, y).then(|| (card.id.clone(), *rect))
            });
        let Some((id, rect)) = hit else { return };
        let Some((column, index)) = self.find(&id) else {
            return;
        };
        self.picked = Some(id.clone());
        self.drag = Some(Drag {
            id,
            column,
            index,
            size: [rect[2], rect[3]],
            grab: [x - rect[0], y - rect[1]],
            at: [x, y],
            moving: false,
        });
    }

    pub fn hold(&mut self, x: f32, y: f32, travel: f32) {
        let Some(drag) = &mut self.drag else { return };
        drag.at = [x, y];
        drag.moving |= travel >= 5.0;
        if !drag.moving {
            return;
        }
        let over = self
            .lanes
            .iter()
            .find(|(_, rect)| x >= rect[0] && x <= rect[0] + rect[2]);
        let Some((&column, _)) = over else { return };
        let Some(lane) = self.view.columns.get(column) else {
            return;
        };
        let middle = y - drag.grab[1] + drag.size[1] / 2.0;
        drag.column = column;
        drag.index = lane
            .cards
            .iter()
            .filter(|card| card.id != drag.id)
            .filter_map(|card| self.cards.get(&card.id))
            .filter(|rect| rect[1] + rect[3] / 2.0 < middle)
            .count();
    }

    pub fn release(&mut self, keep: bool) {
        let Some(drag) = self.drag.take() else { return };
        if keep && !drag.moving {
            self.open(&drag.id);
        } else if keep
            && let Some(from) = self.find(&drag.id)
            && from != (drag.column, drag.index)
        {
            self.undo.push((drag.id.clone(), from.0, from.1));
            self.put(&drag.id, drag.column, drag.index);
        }
        if let Some(view) = self.late.take()
            && self.waiting == 0
        {
            self.view = view;
        }
    }
}

fn inside([left, top, width, height]: &[f32; 4], x: f32, y: f32) -> bool {
    x >= *left && x <= left + width && y >= *top && y <= top + height
}
