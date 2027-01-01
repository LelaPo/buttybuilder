use core::fmt;

use crate::bee::{BeeId, Mutation, Rarity};
use crate::combo::ComboDef;
use crate::hex::{ColumnStagger, HiveMask, Slot};
use crate::Hive;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdviceVerdict {
    AlreadyActive,
    Ideal,
    SafeDuplicates,
    Moderate,
    RiskyUniqueGifted,
    CriticalEvent,
}

impl AdviceVerdict {
    pub const fn code(self) -> &'static str {
        match self {
            Self::AlreadyActive => "active",
            Self::Ideal => "ideal",
            Self::SafeDuplicates => "safe",
            Self::Moderate => "moderate",
            Self::RiskyUniqueGifted => "risky",
            Self::CriticalEvent => "critical",
        }
    }
}

impl fmt::Display for AdviceVerdict {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

#[derive(Debug, Clone)]
pub struct LostBeeInfo {
    pub slot: Slot,
    pub bee: BeeId,
    pub gifted: bool,
    pub mutation: Option<Mutation>,
    pub level: Option<u8>,
    pub target_bee: BeeId,
    pub target_gifted: bool,
    pub total_in_hive: usize,
    pub gifted_in_hive: usize,
    pub is_event: bool,
    pub is_unique_gifted: bool,
    pub is_unique_species: bool,
    pub is_duplicate: bool,
    /// True if another compatible bee exists elsewhere in the hive to swap in instead of rolling.
    pub can_swap_from_hive: bool,
}

#[derive(Debug, Clone)]
pub struct ComboAdviceOption {
    pub slots: Vec<Slot>,
    pub mask: HiveMask,
    pub score: i32,
    pub verdict: AdviceVerdict,
    pub exact_matches: usize,
    pub mutate_only: usize,
    pub cells_to_change: usize,
    pub swappable_count: usize,
    pub lost_bees: Vec<LostBeeInfo>,
}

pub struct AdviceRequest<'a> {
    pub hive: &'a Hive,
    pub combo: &'a ComboDef,
    /// User-locked slots (must already match exact cell requirement if covered).
    pub locked_slots: HiveMask,
    /// Slots owned by OTHER active combos (strictly forbidden to intersect).
    pub reserved_slots: HiveMask,
    pub stagger: ColumnStagger,
    pub limit: usize,
}

/// Rank every valid non-overlapping placement of `combo` on `hive` by real BSS impact:
/// protects Event bees, unique Gifted hive bonuses, and unique species; prefers placements
/// that reuse existing bees or displace harmless duplicates.
pub fn advise_combo(req: &AdviceRequest<'_>) -> Vec<ComboAdviceOption> {
    let occupied = req.hive.occupied_mask();
    let hard_locked = req.locked_slots | req.reserved_slots;

    // Count total and gifted copies of every bee in the current hive once.
    let mut total_counts = [0usize; 64];
    let mut gifted_counts = [0usize; 64];
    for s in Slot::all() {
        if let Some(bs) = req.hive.get(s) {
            let idx = bs.bee as usize;
            total_counts[idx] += 1;
            if bs.gifted {
                gifted_counts[idx] += 1;
            }
        }
    }

    let mut options = Vec::new();

    for (mask, slots) in req.combo.placements(req.stagger) {
        if !mask.is_subset_of(occupied) || mask.intersects(req.reserved_slots) {
            continue;
        }

        // Reject if any user-locked slot covered by this placement does not already match exact.
        let mut locked_ok = true;
        for (cell, &slot) in req.combo.cells.iter().zip(slots.iter()) {
            if req.locked_slots.contains(slot) {
                let matches = req
                    .hive
                    .get(slot)
                    .is_some_and(|bs| bs.matches_req(cell.bee, cell.gifted, cell.mutation));
                if !matches {
                    locked_ok = false;
                    break;
                }
            }
        }
        if !locked_ok {
            continue;
        }

        let mut exact_matches = 0usize;
        let mut mutate_only = 0usize;
        let mut cells_to_change = 0usize;
        let mut swappable_count = 0usize;
        let mut lost_bees = Vec::new();
        let mut score: i32 = 0;

        let mut has_event_loss = false;
        let mut has_unique_gifted_loss = false;
        let mut has_unique_species_loss = false;
        let mut has_gifted_dup_loss = false;

        // Track how many displaced copies of each bee this placement loses (handles losing 2 of 2!).
        let mut lost_total_here = [0usize; 64];
        let mut lost_gifted_here = [0usize; 64];

        for (cell, &slot) in req.combo.cells.iter().zip(slots.iter()) {
            let bs = req.hive.get(slot).expect("subset of occupied");
            if bs.matches_req(cell.bee, cell.gifted, cell.mutation) {
                exact_matches += 1;
                score -= 14;
                continue;
            }
            if bs.matches_req(cell.bee, cell.gifted, None) {
                mutate_only += 1;
                score -= 9;
                score += 2; // small effort for bitterberry/atomic mutation
                continue;
            }

            cells_to_change += 1;
            let idx = bs.bee as usize;
            lost_total_here[idx] += 1;
            if bs.gifted {
                lost_gifted_here[idx] += 1;
            }

            let total_in_hive = total_counts[idx];
            let gifted_in_hive = gifted_counts[idx];
            let is_event = bs.bee.rarity() == Rarity::Event;
            let is_unique_species = total_in_hive <= lost_total_here[idx];
            let is_unique_gifted = bs.gifted && gifted_in_hive <= lost_gifted_here[idx];
            let is_duplicate = if bs.gifted {
                gifted_in_hive > lost_gifted_here[idx]
            } else {
                total_in_hive > lost_total_here[idx]
            };

            let can_swap_from_hive = Slot::all().any(|s| {
                !hard_locked.contains(s)
                    && !mask.contains(s)
                    && req
                        .hive
                        .get(s)
                        .is_some_and(|other| other.matches_req(cell.bee, cell.gifted, None))
            });
            if can_swap_from_hive {
                swappable_count += 1;
                score -= 3;
            }

            if is_event {
                has_event_loss = true;
                score += 1000;
            } else if bs.bee.rarity() == Rarity::Common {
                // Basic Bee cannot be rolled via RJ (needs Basic Egg).
                if is_unique_gifted {
                    has_unique_gifted_loss = true;
                    score += 500;
                } else {
                    score += 60;
                }
            } else if is_unique_gifted {
                has_unique_gifted_loss = true;
                score += 220;
            } else if is_unique_species {
                has_unique_species_loss = true;
                score += 90;
            } else if bs.gifted {
                has_gifted_dup_loss = true;
                score += 28;
            } else {
                score += match bs.bee.rarity() {
                    Rarity::Mythic => 10,
                    Rarity::Legendary => 5,
                    Rarity::Epic => 2,
                    Rarity::Rare => 1,
                    Rarity::Common | Rarity::Event => 60,
                };
            }

            if bs.mutation.is_some() {
                score += 16;
            }

            lost_bees.push(LostBeeInfo {
                slot,
                bee: bs.bee,
                gifted: bs.gifted,
                mutation: bs.mutation,
                level: bs.level,
                target_bee: cell.bee,
                target_gifted: cell.gifted,
                total_in_hive,
                gifted_in_hive,
                is_event,
                is_unique_gifted,
                is_unique_species,
                is_duplicate,
                can_swap_from_hive,
            });
        }

        let verdict = if exact_matches == req.combo.cells.len() {
            score = -10_000;
            AdviceVerdict::AlreadyActive
        } else if has_event_loss {
            AdviceVerdict::CriticalEvent
        } else if has_unique_gifted_loss {
            AdviceVerdict::RiskyUniqueGifted
        } else if cells_to_change == 0 {
            AdviceVerdict::Ideal
        } else if !has_unique_species_loss && !has_gifted_dup_loss {
            AdviceVerdict::SafeDuplicates
        } else {
            AdviceVerdict::Moderate
        };

        options.push(ComboAdviceOption {
            slots,
            mask,
            score,
            verdict,
            exact_matches,
            mutate_only,
            cells_to_change,
            swappable_count,
            lost_bees,
        });
    }

    options.sort_by(|a, b| {
        a.score
            .cmp(&b.score)
            .then_with(|| a.cells_to_change.cmp(&b.cells_to_change))
            .then_with(|| b.exact_matches.cmp(&a.exact_matches))
            .then_with(|| b.swappable_count.cmp(&a.swappable_count))
    });

    if req.limit > 0 && options.len() > req.limit {
        options.truncate(req.limit);
    }
    options
}