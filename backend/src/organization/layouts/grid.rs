use super::{Device, Kind, invalid, repeated};
use crate::db::Result;
use serde::{Deserialize, Serialize};
use std::hash::Hash;
use uuid::Uuid;

pub(in crate::organization) const COLUMNS: u16 = 12;
const MAX_ROWS: u16 = 512;

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(in crate::organization) enum Mode {
    Simple,
    Advanced,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::organization) struct Cell<K> {
    pub kind: K,
    pub x: u16,
    pub y: u16,
    pub width: u16,
    pub height: u16,
    pub visible: bool,
}

impl<K: Copy> Cell<K> {
    fn fits(self) -> bool {
        self.width > 0
            && self.height > 0
            && self
                .x
                .checked_add(self.width)
                .is_some_and(|end| end <= COLUMNS)
            && self
                .y
                .checked_add(self.height)
                .is_some_and(|end| end <= MAX_ROWS)
    }

    // Both cells passed the size and overflow checks before this comparison.
    fn overlaps(self, other: Self) -> bool {
        self.x < other.x + other.width
            && other.x < self.x + self.width
            && self.y < other.y + other.height
            && other.y < self.y + self.height
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::organization) struct Board<K> {
    pub mode: Mode,
    pub blocks: Vec<Cell<K>>,
}

impl Board<Kind> {
    fn new(device: Device) -> Self {
        use Kind::*;
        let geometry = match device {
            Device::Computer => [
                (Today, 0, 0, 12, 4),
                (Characters, 0, 4, 8, 16),
                (Live, 8, 4, 4, 18),
                (Console, 0, 22, 12, 12),
            ],
            Device::Phone => [
                (Characters, 0, 0, 12, 16),
                (Today, 0, 16, 12, 4),
                (Live, 0, 20, 12, 18),
                (Console, 0, 38, 12, 12),
            ],
        };
        Self {
            mode: Mode::Simple,
            blocks: geometry
                .into_iter()
                .map(|(kind, x, y, width, height)| Cell {
                    kind,
                    x,
                    y,
                    width,
                    height,
                    visible: true,
                })
                .collect(),
        }
    }

}

impl<K: Copy + Ord + Hash> Board<K> {
    pub(in crate::organization) fn preview(&mut self, placement: &PlacementPreview<K>, count: usize) -> Result<()> {
        if self.mode != Mode::Advanced {
            return Err(invalid());
        }
        let cell = self.blocks.iter_mut().find(|cell| cell.kind == placement.kind && cell.visible)
            .ok_or_else(invalid)?;
        cell.x = placement.x;
        cell.y = placement.y;
        cell.width = placement.width;
        cell.height = placement.height;
        self.settle(count, Some(placement.kind))
    }

    pub(in crate::organization) fn settle(&mut self, count: usize, anchor: Option<K>) -> Result<()> {
        if self.blocks.len() != count
            || repeated(self.blocks.iter().map(|b| b.kind))
            || self.blocks.iter().any(|b| !b.fits())
        {
            return Err(invalid());
        }
        let mut visible: Vec<_> = self.blocks.iter_mut().filter(|b| b.visible).collect();
        if anchor.is_some_and(|kind| !visible.iter().any(|b| b.kind == kind)) {
            return Err(invalid());
        }
        visible.sort_by_key(|b| (Some(b.kind) != anchor, b.y, b.x, b.kind));
        let mut placed: Vec<Cell<K>> = Vec::with_capacity(visible.len());
        for cell in visible {
            while let Some(bottom) = placed
                .iter()
                .filter(|other| cell.overlaps(**other))
                .map(|other| other.y + other.height)
                .max()
            {
                if anchor.is_none() {
                    return Err(invalid());
                }
                cell.y = bottom;
                if !cell.fits() {
                    return Err(invalid());
                }
            }
            placed.push(*cell);
        }
        Ok(())
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Grids {
    computer: Board<Kind>,
    phone: Board<Kind>,
}

impl Default for Grids {
    fn default() -> Self {
        Self {
            computer: Board::new(Device::Computer),
            phone: Board::new(Device::Phone),
        }
    }
}

impl Grids {
    pub(super) fn get_mut(&mut self, device: Device) -> &mut Board<Kind> {
        match device {
            Device::Computer => &mut self.computer,
            Device::Phone => &mut self.phone,
        }
    }

    pub(super) fn publication_board(&self, phone: bool) -> serde_json::Value {
        serde_json::json!(if phone { &self.phone } else { &self.computer })
    }

    pub(super) fn validate(&mut self, placement: Option<&Placement>) -> Result<()> {
        for (device, board) in [
            (Device::Computer, &mut self.computer),
            (Device::Phone, &mut self.phone),
        ] {
            let anchor = placement.filter(|p| p.device == device).map(|p| p.kind);
            board.settle(4, anchor)?;
        }
        Ok(())
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Placement {
    pub(super) layout: Uuid,
    device: Device,
    kind: Kind,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlacementPreview<K> {
    pub(in crate::organization) layout: Uuid,
    pub(in crate::organization) device: Device,
    pub(in crate::organization) revision: u32,
    kind: K,
    x: u16,
    y: u16,
    width: u16,
    height: u16,
}
