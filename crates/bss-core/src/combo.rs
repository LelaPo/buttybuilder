use std::collections::HashSet;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::bee::{BeeId, Hive, Mutation};
use crate::economy::DataError;
use crate::hex::{Axial, ColumnStagger, HiveMask, Slot, shape_placements};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawComboCell {
    pub q: i8,
    pub r: i8,
    pub bee: String,
    #[serde(default)]
    pub gifted: bool,
    #[serde(default)]
    pub mutation: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RawComboDef {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub bonus: String,
    #[serde(default)]
    pub reward: String,
    pub cells: Vec<RawComboCell>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct RawComboCatalog {
    schema_version: u32,
    #[serde(default)]
    checked_date: String,
    combos: Vec<RawComboDef>,
}

/// Validated, strongly-typed cell requirement inside a Hive Combo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ComboCell {
    pub offset: Axial,
    pub bee: BeeId,
    pub gifted: bool,
    pub mutation: Option<Mutation>,
}

/// Validated Hive Combo definition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComboDef {
    pub id: String,
    pub name: String,
    pub tags: Vec<String>,
    pub bonus: String,
    pub reward: String,
    pub cells: Vec<ComboCell>,
}

impl ComboDef {
    pub fn from_raw(raw: RawComboDef) -> Result<Self, DataError> {
        if raw.id.trim().is_empty() {
            return Err(DataError::Validation("combo has empty id".into()));
        }
        if raw.cells.len() < 2 {
            return Err(DataError::Validation(format!(
                "combo '{}' must have at least 2 cells",
                raw.id
            )));
        }
        let mut seen = HashSet::new();
        let mut cells = Vec::with_capacity(raw.cells.len());
        for c in raw.cells {
            let offset = Axial::new(c.q, c.r);
            if !seen.insert(offset) {
                return Err(DataError::Validation(format!(
                    "combo '{}' has duplicate cell ({}, {})",
                    raw.id, c.q, c.r
                )));
            }
            let bee = BeeId::from_code(&c.bee).ok_or_else(|| {
                DataError::Validation(format!(
                    "combo '{}' references unknown bee code '{}'",
                    raw.id, c.bee
                ))
            })?;
            let mutation = match c.mutation {
                Some(ref m) => Some(Mutation::from_code(m).ok_or_else(|| {
                    DataError::Validation(format!(
                        "combo '{}' references unknown mutation code '{}'",
                        raw.id, m
                    ))
                })?),
                None => None,
            };
            cells.push(ComboCell {
                offset,
                bee,
                gifted: c.gifted,
                mutation,
            });
        }
        Ok(Self {
            id: raw.id,
            name: raw.name,
            tags: raw.tags,
            bonus: raw.bonus,
            reward: raw.reward,
            cells,
        })
    }

    pub fn shape(&self) -> Vec<Axial> {
        self.cells.iter().map(|c| c.offset).collect()
    }

    /// Generate every valid concrete placement of this combo inside the 5x10 hive.
    pub fn placements(&self, stagger: ColumnStagger) -> Vec<(HiveMask, Vec<Slot>)> {
        let shape = self.shape();
        shape_placements(&shape, stagger)
    }

    /// Does this combo currently match the hive at `concrete_slots` (order matches `self.cells`)?
    pub fn matches_at(&self, hive: &Hive, concrete_slots: &[Slot]) -> bool {
        if concrete_slots.len() != self.cells.len() {
            return false;
        }
        for (req, &slot) in self.cells.iter().zip(concrete_slots.iter()) {
            let Some(bs) = hive.get(slot) else {
                return false;
            };
            if !bs.matches_req(req.bee, req.gifted, req.mutation) {
                return false;
            }
        }
        true
    }
}

/// Collection of validated Hive Combos loaded from `data/combos.json`.
#[derive(Debug, Clone)]
pub struct ComboCatalog {
    pub checked_date: String,
    pub combos: Vec<ComboDef>,
}

impl ComboCatalog {
    pub fn load(path: impl AsRef<Path>) -> Result<Self, DataError> {
        let raw = fs::read_to_string(path)?;
        let parsed: RawComboCatalog = serde_json::from_str(&raw)?;
        if parsed.schema_version != 1 {
            return Err(DataError::Validation(format!(
                "unsupported combos schema_version {}",
                parsed.schema_version
            )));
        }
        let mut ids = HashSet::new();
        let mut combos = Vec::with_capacity(parsed.combos.len());
        for rc in parsed.combos {
            if !ids.insert(rc.id.clone()) {
                return Err(DataError::Validation(format!(
                    "duplicate combo id '{}'",
                    rc.id
                )));
            }
            combos.push(ComboDef::from_raw(rc)?);
        }
        Ok(Self {
            checked_date: parsed.checked_date,
            combos,
        })
    }

    pub fn by_id(&self, id: &str) -> Option<&ComboDef> {
        self.combos.iter().find(|c| c.id == id)
    }

    /// Find all non-conflicting matches of catalog combos currently present on `hive`.
    /// (Greedy preview by order; exact conflict resolution lives in the solver crate module.)
    pub fn find_matches(&self, hive: &Hive, stagger: ColumnStagger) -> Vec<(&ComboDef, HiveMask)> {
        let mut found = Vec::new();
        for combo in &self.combos {
            for (mask, slots) in combo.placements(stagger) {
                if combo.matches_at(hive, &slots) {
                    found.push((combo, mask));
                }
            }
        }
        found
    }
}