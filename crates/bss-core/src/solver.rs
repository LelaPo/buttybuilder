use core::fmt;
use std::time::{Duration, Instant};

use crate::bee::{BeeId, BeeSlot, Hive, Mutation, Rarity};
use crate::combo::ComboDef;
use crate::dsl::Action;
use crate::economy::{EconomyData, PlayerBudget};
use crate::hex::{ColumnStagger, HIVE_SLOTS, HiveMask, Slot};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DesiredBee {
    pub bee: BeeId,
    pub gifted: bool,
    pub min_count: u8,
}

impl DesiredBee {
    pub const fn new(bee: BeeId, gifted: bool, min_count: u8) -> Self {
        Self {
            bee,
            gifted,
            min_count,
        }
    }
}

/// Policy controlling which unmarked bees the solver is allowed to suggest sacrificing via RJ.
/// Common and Event bees, locked slots, and reserved active-combo slots are ALWAYS protected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AutoReplacePolicy {
    pub max_rarity: Option<Rarity>,
    pub protect_gifted: bool,
    pub protect_mutated: bool,
}

impl Default for AutoReplacePolicy {
    fn default() -> Self {
        Self::disabled()
    }
}

impl AutoReplacePolicy {
    pub const fn disabled() -> Self {
        Self {
            max_rarity: None,
            protect_gifted: true,
            protect_mutated: true,
        }
    }

    pub const fn up_to(max_rarity: Rarity) -> Self {
        Self {
            max_rarity: Some(max_rarity),
            protect_gifted: true,
            protect_mutated: true,
        }
    }

    fn rarity_rank(r: Rarity) -> Option<u8> {
        match r {
            Rarity::Rare => Some(1),
            Rarity::Epic => Some(2),
            Rarity::Legendary => Some(3),
            Rarity::Mythic => Some(4),
            // Never auto-sacrifice irreplaceable bees.
            Rarity::Common | Rarity::Event => None,
        }
    }

    pub fn allows(&self, bs: BeeSlot) -> bool {
        let Some(max_r) = self.max_rarity else {
            return false;
        };
        let (Some(cur_rank), Some(max_rank)) =
            (Self::rarity_rank(bs.bee.rarity()), Self::rarity_rank(max_r))
        else {
            return false;
        };
        if cur_rank > max_rank {
            return false;
        }
        if self.protect_gifted && bs.gifted {
            return false;
        }
        if self.protect_mutated && bs.mutation.is_some() {
            return false;
        }
        true
    }
}

#[derive(Debug, Clone)]
pub struct SolveRequest<'a> {
    pub hive: &'a Hive,
    pub target_combos: Vec<&'a ComboDef>,
    pub desired_bees: Vec<DesiredBee>,
    /// Slots pinned by user (never moved, never rolled; MAY be matched in place by target combos).
    pub locked_slots: HiveMask,
    /// Slots owned by *other* active combos (strictly forbidden for target combos to share!).
    pub reserved_slots: HiveMask,
    /// Slots user explicitly allowed to destroy/roll via RJ (sacrifice cost = 0).
    pub replaceable_slots: HiveMask,
    /// Slots whose *original* bees must NOT survive in the final hive (sacrifice cost = 0).
    pub must_remove_slots: HiveMask,
    /// Optional policy to auto-suggest cheap unmarked bees to replace.
    pub auto_replace: AutoReplacePolicy,
    pub budget: PlayerBudget,
    pub economy: &'a EconomyData,
    pub stagger: ColumnStagger,
    pub max_nodes: Option<u64>,
    pub time_limit_ms: Option<u64>,
}

#[derive(Debug, Clone)]
pub struct PlacedCombo {
    pub combo_id: String,
    pub combo_name: String,
    pub mask: HiveMask,
    pub slots: Vec<Slot>,
}

#[derive(Debug, Clone)]
pub struct SuggestedRemoval {
    pub slot: Slot,
    pub bee: BeeId,
    pub gifted: bool,
    pub mutation: Option<Mutation>,
    pub bee_value_honey: f64,
}

#[derive(Debug, Clone)]
pub struct CostBreakdown {
    pub swaps_used: u64,
    pub swapper_tickets: u64,
    pub expected_rj: f64,
    pub expected_rj_honey: f64,
    pub sacrifice_honey: f64,
    pub total_honey_equiv: f64,
    pub mutations_needed: u64,
}

#[derive(Debug, Clone)]
pub struct SolveSolution {
    pub placements: Vec<PlacedCombo>,
    pub actions: Vec<Action>,
    pub remaining_removals: Vec<Slot>,
    /// Unmarked bees the solver recommends sacrificing (because they enable the plan or save swappers).
    pub suggested_removals: Vec<SuggestedRemoval>,
    /// Full replaceable mask used (user-marked + must_remove + auto-replace candidates).
    pub effective_replaceable: HiveMask,
    pub cost: CostBreakdown,
    pub nodes_explored: u64,
    pub elapsed_ns: u64,
    pub timed_out: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SolveError {
    NoFeasibleSolution,
    EmptyGoal,
    TimedOut,
}

impl fmt::Display for SolveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoFeasibleSolution => write!(f, "no feasible plan found with given constraints"),
            Self::EmptyGoal => write!(
                f,
                "provide at least one target combo, desired bee, or slot to remove"
            ),
            Self::TimedOut => write!(f, "search time limit reached before finding a valid plan"),
        }
    }
}

impl std::error::Error for SolveError {}

#[derive(Debug, Clone, Copy)]
struct TargetCell {
    slot: Slot,
    bee: BeeId,
    gifted: bool,
    mutation: Option<Mutation>,
}

#[derive(Debug, Clone, Copy)]
enum FillChoice {
    Source(Slot),
    Roll,
}

struct TransitionPlan {
    actions: Vec<Action>,
    remaining_removals: Vec<Slot>,
    suggested_removals: Vec<SuggestedRemoval>,
    swaps_used: u64,
    expected_rj: f64,
    sacrifice_honey: f64,
    mutations_needed: u64,
}

const MISSING_MUTATION_PENALTY: f64 = 1e15;
const MUTATION_SACRIFICE_PENALTY: f64 = 25e9;
const UNREMOVED_TIEBREAK: f64 = 1.0;

fn bee_sacrifice_value(bs: BeeSlot, economy: &EconomyData) -> f64 {
    let base = economy
        .expected_roll_honey(bs.bee, bs.gifted)
        .unwrap_or(f64::INFINITY);
    let mut_pen = if bs.mutation.is_some() {
        MUTATION_SACRIFICE_PENALTY
    } else {
        0.0
    };
    base + mut_pen
}

pub fn solve(req: &SolveRequest<'_>) -> Result<SolveSolution, SolveError> {
    let started = Instant::now();

    if req.target_combos.is_empty()
        && req.desired_bees.is_empty()
        && req.must_remove_slots.is_empty()
    {
        return Err(SolveError::EmptyGoal);
    }

    let occupied = req.hive.occupied_mask();
    let reserved = req.reserved_slots;
    let hard_locked = req.locked_slots | reserved;
    let must_remove = req.must_remove_slots & !hard_locked & occupied;
    let user_replaceable = (req.replaceable_slots | must_remove) & !hard_locked;

    // Auto-replaceable pool: unmarked occupied bees allowed by AutoReplacePolicy.
    let mut auto_replaceable = HiveMask::EMPTY;
    let mut sacrifice_cost = [0.0f64; HIVE_SLOTS];
    if req.auto_replace.max_rarity.is_some() {
        for s in Slot::all() {
            if hard_locked.contains(s) || user_replaceable.contains(s) {
                continue;
            }
            if let Some(bs) = req.hive.get(s) {
                if req.auto_replace.allows(bs) {
                    auto_replaceable |= HiveMask::from_slot(s);
                    sacrifice_cost[s.index() as usize] = bee_sacrifice_value(bs, req.economy);
                }
            }
        }
    }
    let effective_replaceable = user_replaceable | auto_replaceable;

    let mut desired: Vec<DesiredBee> = req
        .desired_bees
        .iter()
        .copied()
        .filter(|d| d.min_count > 0)
        .collect();
    desired.sort_by_key(|d| (!d.gifted, d.bee));

    let mut combo_options: Vec<(&ComboDef, Vec<(HiveMask, Vec<Slot>, usize)>)> = req
        .target_combos
        .iter()
        .map(|&combo| {
            let mut valid: Vec<(HiveMask, Vec<Slot>, usize)> = combo
                .placements(req.stagger)
                .into_iter()
                .filter_map(|(mask, slots)| {
                    if !mask.is_subset_of(occupied) || mask.intersects(reserved) {
                        return None;
                    }
                    let mut in_place_matches = 0usize;
                    for (cell, &slot) in combo.cells.iter().zip(slots.iter()) {
                        let matches = req
                            .hive
                            .get(slot)
                            .is_some_and(|bs| bs.matches_req(cell.bee, cell.gifted, cell.mutation));
                        if hard_locked.contains(slot) && !matches {
                            return None;
                        }
                        if matches && !must_remove.contains(slot) {
                            in_place_matches += 1;
                        }
                    }
                    Some((mask, slots, in_place_matches))
                })
                .collect();
            valid.sort_by(|a, b| {
                b.2.cmp(&a.2)
                    .then_with(|| (b.0 & must_remove).len().cmp(&(a.0 & must_remove).len()))
                    .then_with(|| {
                        (b.0 & user_replaceable)
                            .len()
                            .cmp(&(a.0 & user_replaceable).len())
                    })
            });
            (combo, valid)
        })
        .collect();

    if combo_options.iter().any(|(_, opts)| opts.is_empty()) {
        return Err(SolveError::NoFeasibleSolution);
    }

    combo_options.sort_by(|a, b| {
        let a_exact = a.1.first().is_some_and(|x| x.2 == a.0.cells.len());
        let b_exact = b.1.first().is_some_and(|x| x.2 == b.0.cells.len());
        b_exact
            .cmp(&a_exact)
            .then_with(|| a.1.len().cmp(&b.1.len()))
    });

    let deadline = req
        .time_limit_ms
        .map(|ms| started + Duration::from_millis(ms));

    let mut ctx = SearchCtx {
        req,
        locked: hard_locked,
        user_replaceable,
        effective_replaceable,
        must_remove,
        sacrifice_cost,
        desired,
        combo_options,
        best_score: f64::INFINITY,
        best_solution: None,
        nodes_explored: 0,
        deadline,
        timed_out: false,
        chosen: Vec::with_capacity(req.target_combos.len()),
    };

    ctx.search_combos(0, reserved);

    let elapsed_ns = started.elapsed().as_nanos().min(u64::MAX as u128) as u64;

    match ctx.best_solution {
        Some(mut sol) => {
            sol.timed_out = ctx.timed_out;
            sol.nodes_explored = ctx.nodes_explored;
            sol.elapsed_ns = elapsed_ns;
            Ok(sol)
        }
        None if ctx.timed_out => Err(SolveError::TimedOut),
        None => Err(SolveError::NoFeasibleSolution),
    }
}

struct SearchCtx<'a, 'b> {
    req: &'a SolveRequest<'b>,
    locked: HiveMask,
    user_replaceable: HiveMask,
    effective_replaceable: HiveMask,
    must_remove: HiveMask,
    sacrifice_cost: [f64; HIVE_SLOTS],
    desired: Vec<DesiredBee>,
    combo_options: Vec<(&'b ComboDef, Vec<(HiveMask, Vec<Slot>, usize)>)>,
    best_score: f64,
    best_solution: Option<SolveSolution>,
    nodes_explored: u64,
    deadline: Option<Instant>,
    timed_out: bool,
    chosen: Vec<(&'b ComboDef, HiveMask, Vec<Slot>)>,
}

impl<'a, 'b> SearchCtx<'a, 'b> {
    #[inline]
    fn tick(&mut self) -> bool {
        self.nodes_explored += 1;
        if let Some(limit) = self.req.max_nodes {
            if self.nodes_explored >= limit {
                self.timed_out = true;
                return false;
            }
        }
        if (self.nodes_explored & 63) == 0 {
            if let Some(d) = self.deadline {
                if Instant::now() >= d {
                    self.timed_out = true;
                    return false;
                }
            }
        }
        !self.timed_out
    }

    fn search_combos(&mut self, idx: usize, used_mask: HiveMask) {
        if self.best_score == 0.0 || !self.tick() {
            return;
        }

        if idx == self.combo_options.len() {
            self.evaluate_layout();
            return;
        }

        if !self.partial_layout_feasible() {
            return;
        }

        let combo = self.combo_options[idx].0;
        let opts_len = self.combo_options[idx].1.len();

        for i in 0..opts_len {
            if self.best_score == 0.0 || self.timed_out {
                return;
            }
            let (mask, ref slots, _) = self.combo_options[idx].1[i];
            if mask.intersects(used_mask) {
                continue;
            }
            let slots_cloned = slots.clone();
            self.chosen.push((combo, mask, slots_cloned));
            self.search_combos(idx + 1, used_mask | mask);
            self.chosen.pop();
        }
    }

    fn partial_layout_feasible(&self) -> bool {
        let mut used_supply = HiveMask::EMPTY;
        for (combo, _, slots) in &self.chosen {
            for (cell, &slot) in combo.cells.iter().zip(slots.iter()) {
                if self.locked.contains(slot) {
                    used_supply |= HiveMask::from_slot(slot);
                    continue;
                }
                if !self.must_remove.contains(slot)
                    && self
                        .req
                        .hive
                        .get(slot)
                        .is_some_and(|bs| bs.matches_req(cell.bee, cell.gifted, cell.mutation))
                {
                    used_supply |= HiveMask::from_slot(slot);
                }
            }
        }

        let mut extra_rj_slots_needed = 0usize;
        let mut deficit_honey = 0.0f64;
        let mut deficit_counts: Vec<(BeeId, bool, usize)> = Vec::new();
        for (combo, _, slots) in &self.chosen {
            for (cell, &slot) in combo.cells.iter().zip(slots.iter()) {
                if used_supply.contains(slot) {
                    continue;
                }
                if let Some(entry) = deficit_counts
                    .iter_mut()
                    .find(|(b, g, _)| *b == cell.bee && *g == cell.gifted)
                {
                    entry.2 += 1;
                } else {
                    deficit_counts.push((cell.bee, cell.gifted, 1));
                }
            }
        }

        for (bee, gifted, needed) in deficit_counts {
            let supply = Slot::all()
                .filter(|&s| {
                    !self.locked.contains(s)
                        && !self.must_remove.contains(s)
                        && !used_supply.contains(s)
                        && self
                            .req
                            .hive
                            .get(s)
                            .is_some_and(|bs| bs.matches_req(bee, gifted, None))
                })
                .count();
            if needed > supply {
                let short = needed - supply;
                let Some(h) = self.req.economy.expected_roll_honey(bee, gifted) else {
                    return false;
                };
                extra_rj_slots_needed += short;
                deficit_honey += h * (short as f64);
            }
        }

        if extra_rj_slots_needed > self.effective_replaceable.len() as usize {
            return false;
        }
        deficit_honey < self.best_score
    }

    fn evaluate_layout(&mut self) {
        let mut targets = Vec::new();
        for (combo, _, slots) in &self.chosen {
            for (cell, &slot) in combo.cells.iter().zip(slots.iter()) {
                targets.push(TargetCell {
                    slot,
                    bee: cell.bee,
                    gifted: cell.gifted,
                    mutation: cell.mutation,
                });
            }
        }

        let target_mask: HiveMask = targets
            .iter()
            .fold(HiveMask::EMPTY, |acc, t| acc | HiveMask::from_slot(t.slot));

        let mut order: Vec<usize> = (0..targets.len()).collect();
        order.sort_by_key(|&i| {
            let t = targets[i];
            if self.locked.contains(t.slot) {
                0
            } else if !self.must_remove.contains(t.slot)
                && self
                    .req
                    .hive
                    .get(t.slot)
                    .is_some_and(|bs| bs.matches_req(t.bee, t.gifted, t.mutation))
            {
                1
            } else if t.mutation.is_some()
                || self.req.economy.expected_rj(t.bee, t.gifted).is_none()
            {
                2
            } else {
                3
            }
        });
        let ordered_targets: Vec<TargetCell> = order.into_iter().map(|i| targets[i]).collect();

        let mut choices = vec![FillChoice::Roll; ordered_targets.len()];
        let mut best_for_layout: Option<(f64, f64, TransitionPlan)> = None;

        let mut trans_nodes = 0u64;
        self.solve_transition(
            0,
            &ordered_targets,
            target_mask,
            HiveMask::EMPTY,
            &mut choices,
            0.0,
            &mut trans_nodes,
            &mut best_for_layout,
        );

        if let Some((score, total_honey_equiv, plan)) = best_for_layout {
            if score < self.best_score {
                self.best_score = score;
                let placements = self
                    .chosen
                    .iter()
                    .map(|(combo, mask, slots)| PlacedCombo {
                        combo_id: combo.id.clone(),
                        combo_name: combo.name.clone(),
                        mask: *mask,
                        slots: slots.clone(),
                    })
                    .collect();
                let swapper_tickets = self
                    .req
                    .economy
                    .swappers_ticket_cost(plan.swaps_used, self.req.budget);
                let expected_rj_honey = plan.expected_rj * self.req.economy.rj_honey_cost;
                self.best_solution = Some(SolveSolution {
                    placements,
                    actions: plan.actions,
                    remaining_removals: plan.remaining_removals,
                    suggested_removals: plan.suggested_removals,
                    effective_replaceable: self.effective_replaceable,
                    cost: CostBreakdown {
                        swaps_used: plan.swaps_used,
                        swapper_tickets,
                        expected_rj: plan.expected_rj,
                        expected_rj_honey,
                        sacrifice_honey: plan.sacrifice_honey,
                        total_honey_equiv,
                        mutations_needed: plan.mutations_needed,
                    },
                    nodes_explored: self.nodes_explored,
                    elapsed_ns: 0,
                    timed_out: self.timed_out,
                });
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn solve_transition(
        &mut self,
        idx: usize,
        targets: &[TargetCell],
        target_mask: HiveMask,
        used_sources: HiveMask,
        choices: &mut [FillChoice],
        rj_honey_so_far: f64,
        trans_nodes: &mut u64,
        best: &mut Option<(f64, f64, TransitionPlan)>,
    ) {
        *trans_nodes += 1;
        if *trans_nodes > 4_000 || !self.tick() {
            return;
        }

        let cap = best
            .as_ref()
            .map(|(s, _, _)| *s)
            .unwrap_or(self.best_score);
        if cap == 0.0 || rj_honey_so_far >= cap {
            return;
        }

        if idx == targets.len() {
            if let Some(plan) = build_transition_plan(
                self.req.hive,
                targets,
                choices,
                &self.desired,
                self.locked,
                self.user_replaceable,
                self.effective_replaceable,
                self.must_remove,
                &self.sacrifice_cost,
                self.req.economy,
            ) {
                let total_honey = plan.expected_rj * self.req.economy.rj_honey_cost
                    + plan.sacrifice_honey
                    + self
                        .req
                        .economy
                        .swappers_honey_equiv(plan.swaps_used, self.req.budget)
                    + (plan.mutations_needed as f64) * MISSING_MUTATION_PENALTY;
                let score =
                    total_honey + (plan.remaining_removals.len() as f64) * UNREMOVED_TIEBREAK;
                if score < cap {
                    *best = Some((score, total_honey, plan));
                }
            }
            return;
        }

        let t = targets[idx];
        let cur_slot_usable = !self.must_remove.contains(t.slot);
        let cur_slot_matches = self
            .req
            .hive
            .get(t.slot)
            .is_some_and(|bs| bs.matches_req(t.bee, t.gifted, t.mutation));

        if self.locked.contains(t.slot) {
            if !used_sources.contains(t.slot) && cur_slot_matches {
                choices[idx] = FillChoice::Source(t.slot);
                self.solve_transition(
                    idx + 1,
                    targets,
                    target_mask,
                    used_sources | HiveMask::from_slot(t.slot),
                    choices,
                    rj_honey_so_far,
                    trans_nodes,
                    best,
                );
            }
            return;
        }

        if cur_slot_usable && cur_slot_matches && !used_sources.contains(t.slot) {
            choices[idx] = FillChoice::Source(t.slot);
            self.solve_transition(
                idx + 1,
                targets,
                target_mask,
                used_sources | HiveMask::from_slot(t.slot),
                choices,
                rj_honey_so_far,
                trans_nodes,
                best,
            );
            if best.as_ref().is_some_and(|(s, _, _)| *s == 0.0) {
                return;
            }
        }

        let mut outside_user_rep_tried = false;
        let mut outside_auto_rep_tried = false;
        let mut outside_prot_tried = false;

        for s in Slot::all() {
            if self.timed_out || *trans_nodes > 4_000 {
                return;
            }
            if s == t.slot
                || self.locked.contains(s)
                || self.must_remove.contains(s)
                || used_sources.contains(s)
            {
                continue;
            }
            let Some(bs) = self.req.hive.get(s) else {
                continue;
            };
            if !bs.matches_req(t.bee, t.gifted, t.mutation) {
                continue;
            }
            let inside_targets = target_mask.contains(s);
            if !inside_targets {
                if self.user_replaceable.contains(s) {
                    if outside_user_rep_tried {
                        continue;
                    }
                    outside_user_rep_tried = true;
                } else if self.effective_replaceable.contains(s) {
                    if outside_auto_rep_tried {
                        continue;
                    }
                    outside_auto_rep_tried = true;
                } else {
                    if outside_prot_tried {
                        continue;
                    }
                    outside_prot_tried = true;
                }
            }
            choices[idx] = FillChoice::Source(s);
            self.solve_transition(
                idx + 1,
                targets,
                target_mask,
                used_sources | HiveMask::from_slot(s),
                choices,
                rj_honey_so_far,
                trans_nodes,
                best,
            );
        }

        if let Some(honey) = self.req.economy.expected_roll_honey(t.bee, t.gifted) {
            let mut_pen = if t.mutation.is_some() {
                MISSING_MUTATION_PENALTY
            } else {
                0.0
            };
            if rj_honey_so_far + honey + mut_pen < cap {
                choices[idx] = FillChoice::Roll;
                self.solve_transition(
                    idx + 1,
                    targets,
                    target_mask,
                    used_sources,
                    choices,
                    rj_honey_so_far + honey + mut_pen,
                    trans_nodes,
                    best,
                );
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn build_transition_plan(
    hive: &Hive,
    targets: &[TargetCell],
    choices: &[FillChoice],
    desired: &[DesiredBee],
    locked: HiveMask,
    user_replaceable: HiveMask,
    effective_replaceable: HiveMask,
    must_remove: HiveMask,
    sacrifice_cost: &[f64; HIVE_SLOTS],
    economy: &EconomyData,
) -> Option<TransitionPlan> {
    let mut origin_at: [u8; HIVE_SLOTS] = core::array::from_fn(|i| i as u8);
    let mut pos_of: [u8; HIVE_SLOTS] = core::array::from_fn(|i| i as u8);
    let mut state: [Option<BeeSlot>; HIVE_SLOTS] = core::array::from_fn(|i| {
        let s = Slot::new(i as u8).unwrap();
        hive.get(s)
    });

    let mut actions = Vec::new();
    let mut swaps_used = 0u64;

    // Phase 1: move every kept/matched combo bee to its target slot using swaps.
    for (t, &choice) in targets.iter().zip(choices.iter()) {
        let FillChoice::Source(orig_src) = choice else {
            continue;
        };
        let dst = t.slot.index() as usize;
        let cur = pos_of[orig_src.index() as usize] as usize;
        if cur == dst {
            continue;
        }
        let s_a = Slot::new(cur as u8)?;
        let s_b = Slot::new(dst as u8)?;
        if locked.contains(s_a) || locked.contains(s_b) {
            return None;
        }
        perform_swap(&mut origin_at, &mut pos_of, &mut state, cur, dst);
        actions.push(Action::Swap { a: s_a, b: s_b });
        swaps_used += 1;
    }

    let mut fixed_positions = locked;
    let mut combo_roll_slots = HiveMask::EMPTY;
    for (t, &choice) in targets.iter().zip(choices.iter()) {
        match choice {
            FillChoice::Source(_) => fixed_positions |= HiveMask::from_slot(t.slot),
            FillChoice::Roll => combo_roll_slots |= HiveMask::from_slot(t.slot),
        }
    }

    // Phase 2: rescue any non-replaceable bee sitting on a slot slated for a combo RJ roll.
    // Prefer rescuing into: must_remove (0) -> user_replaceable (0) -> cheapest auto_replaceable!
    for (t, &choice) in targets.iter().zip(choices.iter()) {
        if !matches!(choice, FillChoice::Roll) {
            continue;
        }
        let dst = t.slot.index() as usize;
        let orig_here = Slot::new(origin_at[dst])?;
        if effective_replaceable.contains(orig_here) {
            continue;
        }
        let rescue_pos = find_cheapest_safe_slot(
            &origin_at,
            &state,
            false,
            fixed_positions | combo_roll_slots,
            must_remove,
            user_replaceable,
            effective_replaceable,
            sacrifice_cost,
        )?;
        perform_swap(
            &mut origin_at,
            &mut pos_of,
            &mut state,
            rescue_pos.index() as usize,
            dst,
        );
        actions.push(Action::Swap {
            a: rescue_pos,
            b: t.slot,
        });
        swaps_used += 1;
    }

    let mut expected_rj = 0.0f64;
    let mut sacrifice_honey = 0.0f64;
    let mut mutations_needed = 0u64;
    let mut overwritten_mask = HiveMask::EMPTY;
    let mut suggested_removals = Vec::new();

    // Phase 3: execute combo RJ rolls (recording any auto-suggested sacrifice!).
    for (t, &choice) in targets.iter().zip(choices.iter()) {
        if !matches!(choice, FillChoice::Roll) {
            continue;
        }
        let e = economy.expected_rj(t.bee, t.gifted)?;
        let orig_here = Slot::new(origin_at[t.slot.index() as usize])?;
        if !effective_replaceable.contains(orig_here) {
            return None;
        }
        if !user_replaceable.contains(orig_here) {
            let val = sacrifice_cost[orig_here.index() as usize];
            sacrifice_honey += val;
            if let Some(orig_bs) = hive.get(orig_here) {
                suggested_removals.push(SuggestedRemoval {
                    slot: orig_here,
                    bee: orig_bs.bee,
                    gifted: orig_bs.gifted,
                    mutation: orig_bs.mutation,
                    bee_value_honey: val,
                });
            }
        }
        expected_rj += e;
        state[t.slot.index() as usize] = Some(BeeSlot::new(t.bee, t.gifted));
        overwritten_mask |= HiveMask::from_slot(t.slot);
        actions.push(Action::Roll {
            slot: t.slot,
            target: t.bee,
            gifted: t.gifted,
            expected_rj: Some(e.round() as u64),
        });
        if let Some(m) = t.mutation {
            mutations_needed += 1;
            if let Some(ref mut bs) = state[t.slot.index() as usize] {
                bs.mutation = Some(m);
            }
            actions.push(Action::Mutate {
                slot: t.slot,
                mutation: m,
            });
        }
    }

    // Phase 4: satisfy `desired_bees` counts (reusing combo + kept bees first!).
    if !desired.is_empty() {
        let mut protected_for_desired = fixed_positions | overwritten_mask;
        let mut deficits: Vec<(BeeId, bool, usize)> = Vec::new();

        for d in desired {
            let mut candidates: Vec<(Slot, u8)> = Slot::all()
                .filter_map(|s| {
                    let bs = state[s.index() as usize]?;
                    let orig = Slot::new(origin_at[s.index() as usize]).unwrap();
                    let is_overwritten = overwritten_mask.contains(s);
                    if !is_overwritten && must_remove.contains(orig) {
                        return None;
                    }
                    if !bs.matches_req(d.bee, d.gifted, None) {
                        return None;
                    }
                    let tier = if (fixed_positions | overwritten_mask).contains(s) {
                        0
                    } else if !effective_replaceable.contains(orig) {
                        1
                    } else if !user_replaceable.contains(orig) {
                        2
                    } else {
                        3
                    };
                    Some((s, tier))
                })
                .collect();
            candidates.sort_by_key(|&(_, tier)| tier);

            let mut have = 0usize;
            for (s, _) in candidates {
                if have >= d.min_count as usize {
                    break;
                }
                protected_for_desired |= HiveMask::from_slot(s);
                have += 1;
            }
            if have < d.min_count as usize {
                deficits.push((d.bee, d.gifted, d.min_count as usize - have));
            }
        }

        for (bee, gifted, count) in deficits {
            let e = economy.expected_rj(bee, gifted)?;
            for _ in 0..count {
                let target_slot = find_cheapest_safe_slot(
                    &origin_at,
                    &state,
                    true,
                    protected_for_desired,
                    must_remove,
                    user_replaceable,
                    effective_replaceable,
                    sacrifice_cost,
                )?;
                let orig_here = Slot::new(origin_at[target_slot.index() as usize])?;
                if !effective_replaceable.contains(orig_here) {
                    return None;
                }
                if !user_replaceable.contains(orig_here) {
                    let val = sacrifice_cost[orig_here.index() as usize];
                    sacrifice_honey += val;
                    if let Some(orig_bs) = hive.get(orig_here) {
                        suggested_removals.push(SuggestedRemoval {
                            slot: orig_here,
                            bee: orig_bs.bee,
                            gifted: orig_bs.gifted,
                            mutation: orig_bs.mutation,
                            bee_value_honey: val,
                        });
                    }
                }
                expected_rj += e;
                state[target_slot.index() as usize] = Some(BeeSlot::new(bee, gifted));
                overwritten_mask |= HiveMask::from_slot(target_slot);
                protected_for_desired |= HiveMask::from_slot(target_slot);
                actions.push(Action::Roll {
                    slot: target_slot,
                    target: bee,
                    gifted,
                    expected_rj: Some(e.round() as u64),
                });
            }
        }
    }

    let mut remaining_removals = Vec::new();
    for s in Slot::all() {
        if overwritten_mask.contains(s) {
            continue;
        }
        let orig = Slot::new(origin_at[s.index() as usize]).unwrap();
        if must_remove.contains(orig) {
            remaining_removals.push(s);
        }
    }

    Some(TransitionPlan {
        actions,
        remaining_removals,
        suggested_removals,
        swaps_used,
        expected_rj,
        sacrifice_honey,
        mutations_needed,
    })
}

/// Pick best disposable slot ordered by:
///   tier 0: `must_remove` (cost 0)
///   tier 1: `user_replaceable` (cost 0)
///   tier 2: `auto_replaceable` sorted by lowest `sacrifice_cost` first!
#[allow(clippy::too_many_arguments)]
fn find_cheapest_safe_slot(
    origin_at: &[u8; HIVE_SLOTS],
    state: &[Option<BeeSlot>; HIVE_SLOTS],
    require_occupied: bool,
    blocked: HiveMask,
    must_remove: HiveMask,
    user_replaceable: HiveMask,
    effective_replaceable: HiveMask,
    sacrifice_cost: &[f64; HIVE_SLOTS],
) -> Option<Slot> {
    let mut best: Option<(u8, f64, Slot)> = None;
    for p in Slot::all() {
        if blocked.contains(p) {
            continue;
        }
        if require_occupied && state[p.index() as usize].is_none() {
            continue;
        }
        let orig_p = Slot::new(origin_at[p.index() as usize]).unwrap();
        if !effective_replaceable.contains(orig_p) {
            continue;
        }
        let (tier, cost) = if must_remove.contains(orig_p) {
            (0, 0.0)
        } else if user_replaceable.contains(orig_p) {
            (1, 0.0)
        } else {
            (2, sacrifice_cost[orig_p.index() as usize])
        };
        let better = match best {
            None => true,
            Some((bt, bc, _)) => tier < bt || (tier == bt && cost < bc),
        };
        if better {
            best = Some((tier, cost, p));
        }
    }
    best.map(|(_, _, s)| s)
}

fn perform_swap(
    origin_at: &mut [u8; HIVE_SLOTS],
    pos_of: &mut [u8; HIVE_SLOTS],
    state: &mut [Option<BeeSlot>; HIVE_SLOTS],
    a: usize,
    b: usize,
) {
    let orig_a = origin_at[a];
    let orig_b = origin_at[b];
    origin_at[a] = orig_b;
    origin_at[b] = orig_a;
    pos_of[orig_a as usize] = b as u8;
    pos_of[orig_b as usize] = a as u8;
    state.swap(a, b);
}

pub fn simulate_plan(
    initial: &Hive,
    actions: &[Action],
    locked: HiveMask,
    replaceable: HiveMask,
) -> Result<Hive, String> {
    let mut hive = initial.clone();
    let mut origin_at: [Option<Slot>; HIVE_SLOTS] = core::array::from_fn(|i| Slot::new(i as u8));

    for act in actions {
        match *act {
            Action::Lock { .. } => {}
            Action::Swap { a, b } => {
                if locked.contains(a) || locked.contains(b) {
                    return Err(format!("attempted to swap locked slot ({a}, {b})"));
                }
                hive.swap(a, b);
                origin_at.swap(a.index() as usize, b.index() as usize);
            }
            Action::Roll {
                slot,
                target,
                gifted,
                ..
            } => {
                if locked.contains(slot) {
                    return Err(format!("attempted to roll locked slot {slot}"));
                }
                let orig = origin_at[slot.index() as usize]
                    .ok_or_else(|| format!("missing origin for {slot}"))?;
                if !replaceable.contains(orig) {
                    return Err(format!(
                        "attempted to destroy protected bee originally from {orig} (now at {slot})"
                    ));
                }
                hive.set(slot, Some(BeeSlot::new(target, gifted)));
            }
            Action::Mutate { slot, mutation } => {
                if locked.contains(slot) {
                    return Err(format!("attempted to mutate locked slot {slot}"));
                }
                let mut bs = hive
                    .get(slot)
                    .ok_or_else(|| format!("cannot mutate empty slot {slot}"))?;
                bs.mutation = Some(mutation);
                hive.set(slot, Some(bs));
            }
        }
    }
    Ok(hive)
}