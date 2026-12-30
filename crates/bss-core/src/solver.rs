use core::fmt;

use crate::bee::{BeeId, BeeSlot, Hive, Mutation};
use crate::combo::ComboDef;
use crate::dsl::Action;
use crate::economy::{EconomyData, PlayerBudget};
use crate::hex::{ColumnStagger, HIVE_SLOTS, HiveMask, Slot};

#[derive(Debug, Clone)]
pub struct SolveRequest<'a> {
    pub hive: &'a Hive,
    pub target_combos: Vec<&'a ComboDef>,
    /// Slots that cannot be moved OR overwritten by RJ.
    pub locked_slots: HiveMask,
    /// Slots whose current bees the player is willing to destroy/roll via RJ.
    /// Locked slots are automatically excluded.
    pub replaceable_slots: HiveMask,
    pub budget: PlayerBudget,
    pub economy: &'a EconomyData,
    pub stagger: ColumnStagger,
    /// Search safety cap on explored leaf nodes (None = unlimited).
    pub max_nodes: Option<u64>,
}

#[derive(Debug, Clone)]
pub struct PlacedCombo {
    pub combo_id: String,
    pub combo_name: String,
    pub mask: HiveMask,
    pub slots: Vec<Slot>,
}

#[derive(Debug, Clone)]
pub struct CostBreakdown {
    pub swaps_used: u64,
    pub swapper_tickets: u64,
    pub expected_rj: f64,
    pub expected_rj_honey: f64,
    pub total_honey_equiv: f64,
    pub mutations_needed: u64,
}

#[derive(Debug, Clone)]
pub struct SolveSolution {
    pub placements: Vec<PlacedCombo>,
    pub actions: Vec<Action>,
    pub cost: CostBreakdown,
    pub nodes_explored: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SolveError {
    NoFeasibleSolution,
    EmptyTargetList,
}

impl fmt::Display for SolveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoFeasibleSolution => write!(f, "no feasible non-overlapping placement found"),
            Self::EmptyTargetList => write!(f, "target combo list is empty"),
        }
    }
}

impl std::error::Error for SolveError {}

/// Single required cell in a concrete non-overlapping combo layout.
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

/// Exact simulation state proving safety of swaps + rolls.
struct TransitionPlan {
    actions: Vec<Action>,
    swaps_used: u64,
    expected_rj: f64,
    mutations_needed: u64,
}

/// Penalty weight (in honey) for a missing required mutation (when no mutated bee exists).
/// Large enough to strongly prefer reusing existing mutated bees via swaps.
const MISSING_MUTATION_PENALTY: f64 = 1e15;

pub fn solve(req: &SolveRequest<'_>) -> Result<SolveSolution, SolveError> {
    if req.target_combos.is_empty() {
        return Err(SolveError::EmptyTargetList);
    }

    let occupied = req.hive.occupied_mask();
    let locked = req.locked_slots;
    let replaceable = req.replaceable_slots & !locked;

    // Precompute valid placements per combo, filtering out locked-slot conflicts.
    let mut combo_options: Vec<(&ComboDef, Vec<(HiveMask, Vec<Slot>)>)> = req
        .target_combos
        .iter()
        .map(|&combo| {
            let valid: Vec<(HiveMask, Vec<Slot>)> = combo
                .placements(req.stagger)
                .into_iter()
                .filter(|(mask, slots)| {
                    if !mask.is_subset_of(occupied) {
                        return false;
                    }
                    // Any locked slot covered by this combo MUST already satisfy its cell req.
                    for (cell, &slot) in combo.cells.iter().zip(slots.iter()) {
                        if locked.contains(slot) {
                            let Some(bs) = req.hive.get(slot) else {
                                return false;
                            };
                            if !bs.matches_req(cell.bee, cell.gifted, cell.mutation) {
                                return false;
                            }
                        }
                    }
                    true
                })
                .collect();
            (combo, valid)
        })
        .collect();

    if combo_options.iter().any(|(_, opts)| opts.is_empty()) {
        return Err(SolveError::NoFeasibleSolution);
    }

    // MRV ordering: combo with fewest valid placements first.
    combo_options.sort_by_key(|(_, opts)| opts.len());

    let mut ctx = SearchCtx {
        req,
        locked,
        replaceable,
        combo_options,
        best_cost: f64::INFINITY,
        best_solution: None,
        nodes_explored: 0,
        chosen: Vec::with_capacity(req.target_combos.len()),
    };

    ctx.search_combos(0, HiveMask::EMPTY);

    ctx.best_solution.ok_or(SolveError::NoFeasibleSolution)
}

struct SearchCtx<'a, 'b> {
    req: &'a SolveRequest<'b>,
    locked: HiveMask,
    replaceable: HiveMask,
    combo_options: Vec<(&'b ComboDef, Vec<(HiveMask, Vec<Slot>)>)>,
    best_cost: f64,
    best_solution: Option<SolveSolution>,
    nodes_explored: u64,
    chosen: Vec<(&'b ComboDef, HiveMask, Vec<Slot>)>,
}

impl<'a, 'b> SearchCtx<'a, 'b> {
    fn search_combos(&mut self, idx: usize, used_mask: HiveMask) {
        if let Some(limit) = self.req.max_nodes {
            if self.nodes_explored >= limit {
                return;
            }
        }

        if idx == self.combo_options.len() {
            self.nodes_explored += 1;
            self.evaluate_layout();
            return;
        }

        // Fast admissible check on partial layout: if required bees cannot even be supplied
        // via unlocked bees + RJ, prune early.
        if !self.partial_layout_feasible() {
            return;
        }

        let combo = self.combo_options[idx].0;
        let opts_len = self.combo_options[idx].1.len();

        // Order candidate placements by how many cells already match in place (strong heuristic).
        let mut ranked: Vec<(usize, usize)> = (0..opts_len)
            .filter_map(|i| {
                let (mask, ref slots) = self.combo_options[idx].1[i];
                if mask.intersects(used_mask) {
                    return None;
                }
                let matches = combo
                    .cells
                    .iter()
                    .zip(slots.iter())
                    .filter(|&(c, s)| {
                        self.req
                            .hive
                            .get(*s)
                            .is_some_and(|bs| bs.matches_req(c.bee, c.gifted, c.mutation))
                    })
                    .count();
                Some((i, matches))
            })
            .collect();
        ranked.sort_by(|a, b| b.1.cmp(&a.1));

        for (i, _) in ranked {
            let (mask, slots) = self.combo_options[idx].1[i].clone();
            self.chosen.push((combo, mask, slots));
            self.search_combos(idx + 1, used_mask | mask);
            self.chosen.pop();
        }
    }

    /// Admissible lower bound on RJ honey cost for the currently placed partial combo cells.
    fn partial_layout_feasible(&self) -> bool {
        let mut lb_honey = 0.0f64;
        let mut used_supply = HiveMask::EMPTY;
        for (combo, _, slots) in &self.chosen {
            for (cell, &slot) in combo.cells.iter().zip(slots.iter()) {
                if self.locked.contains(slot) {
                    used_supply |= HiveMask::from_slot(slot);
                    continue;
                }
                if self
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
                    return false; // unrollable bee deficit (Common/Event)
                };
                extra_rj_slots_needed += short;
                deficit_honey += h * (short as f64);
            }
        }

        if extra_rj_slots_needed > self.replaceable.len() as usize {
            return false;
        }
        lb_honey += deficit_honey;
        lb_honey < self.best_cost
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

        let mut choices = vec![FillChoice::Roll; targets.len()];
        let mut best_plan_for_layout: Option<(f64, TransitionPlan)> = None;

        self.solve_transition(
            0,
            &targets,
            target_mask,
            HiveMask::EMPTY,
            &mut choices,
            0.0,
            &mut best_plan_for_layout,
        );

        if let Some((total_cost, plan)) = best_plan_for_layout {
            if total_cost < self.best_cost {
                self.best_cost = total_cost;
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
                    cost: CostBreakdown {
                        swaps_used: plan.swaps_used,
                        swapper_tickets,
                        expected_rj: plan.expected_rj,
                        expected_rj_honey,
                        total_honey_equiv: total_cost,
                        mutations_needed: plan.mutations_needed,
                    },
                    nodes_explored: self.nodes_explored,
                });
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn solve_transition(
        &self,
        idx: usize,
        targets: &[TargetCell],
        target_mask: HiveMask,
        used_sources: HiveMask,
        choices: &mut [FillChoice],
        rj_honey_so_far: f64,
        best: &mut Option<(f64, TransitionPlan)>,
    ) {
        let cap = best.as_ref().map(|(c, _)| *c).unwrap_or(self.best_cost);
        if rj_honey_so_far >= cap {
            return;
        }

        if idx == targets.len() {
            if let Some(plan) = build_transition_plan(
                self.req.hive,
                targets,
                choices,
                self.locked,
                self.replaceable,
                self.req.economy,
            ) {
                let total = plan.expected_rj * self.req.economy.rj_honey_cost
                    + self
                        .req
                        .economy
                        .swappers_honey_equiv(plan.swaps_used, self.req.budget)
                    + (plan.mutations_needed as f64) * MISSING_MUTATION_PENALTY;
                if total < cap {
                    *best = Some((total, plan));
                }
            }
            return;
        }

        let t = targets[idx];
        let cur_slot_matches = self
            .req
            .hive
            .get(t.slot)
            .is_some_and(|bs| bs.matches_req(t.bee, t.gifted, t.mutation));

        // 1. Locked slot: MUST stay in place (already verified to match).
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
                    best,
                );
            }
            return;
        }

        // 2. Keep in place (0 swaps, 0 RJ) — tried first for tightest upper bound!
        if cur_slot_matches && !used_sources.contains(t.slot) {
            choices[idx] = FillChoice::Source(t.slot);
            self.solve_transition(
                idx + 1,
                targets,
                target_mask,
                used_sources | HiveMask::from_slot(t.slot),
                choices,
                rj_honey_so_far,
                best,
            );
        }

        // 3. Swap from another compatible unlocked source slot.
        //    Symmetry reduction:
        //    - Try ALL compatible sources inside `target_mask` (they can close cycles!).
        //    - Outside `target_mask`, try at most ONE replaceable representative and ONE protected representative.
        let mut outside_rep_tried = false;
        let mut outside_prot_tried = false;

        for s in Slot::all() {
            if s == t.slot || self.locked.contains(s) || used_sources.contains(s) {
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
                if self.replaceable.contains(s) {
                    if outside_rep_tried {
                        continue;
                    }
                    outside_rep_tried = true;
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
                best,
            );
        }

        // 4. Fill via Royal Jelly roll (only if bee is rollable; mutation adds manual MT step).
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
                    best,
                );
            }
        }
    }
}

/// Convert a concrete source/roll assignment into an explicit, verified sequence of
/// `SW`, `RJ`, and `MT` actions.
///
/// Guarantees:
/// - Locked slots are never touched.
/// - Non-replaceable bees are never destroyed by `RJ` (if a roll must land on a protected
///   slot, a spare replaceable bee is swapped in first to rescue the protected bee).
/// - Cycle moves of length `k` automatically emit exactly `k - 1` swaps.
fn build_transition_plan(
    hive: &Hive,
    targets: &[TargetCell],
    choices: &[FillChoice],
    locked: HiveMask,
    replaceable: HiveMask,
    economy: &EconomyData,
) -> Option<TransitionPlan> {
    let mut origin_at: [u8; HIVE_SLOTS] = core::array::from_fn(|i| i as u8);
    let mut pos_of: [u8; HIVE_SLOTS] = core::array::from_fn(|i| i as u8);

    let mut actions = Vec::new();
    let mut swaps_used = 0u64;

    // Phase 1: move every kept/matched bee to its target slot using swaps.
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
        perform_swap(&mut origin_at, &mut pos_of, cur, dst);
        actions.push(Action::Swap { a: s_a, b: s_b });
        swaps_used += 1;
    }

    // Slots whose bees must remain untouched from Phase 2 onward (locked + all placed sources).
    let mut fixed_positions = locked;
    for (t, &choice) in targets.iter().zip(choices.iter()) {
        if matches!(choice, FillChoice::Source(_)) {
            fixed_positions |= HiveMask::from_slot(t.slot);
        }
    }

    // Phase 2: rescue any non-replaceable bee currently sitting on a slot slated for RJ.
    let mut roll_slots = HiveMask::EMPTY;
    for (t, &choice) in targets.iter().zip(choices.iter()) {
        if matches!(choice, FillChoice::Roll) {
            roll_slots |= HiveMask::from_slot(t.slot);
        }
    }

    for (t, &choice) in targets.iter().zip(choices.iter()) {
        if !matches!(choice, FillChoice::Roll) {
            continue;
        }
        let dst = t.slot.index() as usize;
        let orig_here = Slot::new(origin_at[dst])?;
        if replaceable.contains(orig_here) {
            continue;
        }
        let rescue_pos = Slot::all().find(|&p| {
            if fixed_positions.contains(p) || roll_slots.contains(p) {
                return false;
            }
            let orig_p = Slot::new(origin_at[p.index() as usize]).unwrap();
            replaceable.contains(orig_p)
        })?;
        perform_swap(&mut origin_at, &mut pos_of, rescue_pos.index() as usize, dst);
        actions.push(Action::Swap {
            a: rescue_pos,
            b: t.slot,
        });
        swaps_used += 1;
    }

    // Phase 3: execute RJ rolls (and optional mutation notes) on safe slots.
    let mut expected_rj = 0.0f64;
    let mut mutations_needed = 0u64;
    for (t, &choice) in targets.iter().zip(choices.iter()) {
        if !matches!(choice, FillChoice::Roll) {
            continue;
        }
        let e = economy.expected_rj(t.bee, t.gifted)?;
        let orig_here = Slot::new(origin_at[t.slot.index() as usize])?;
        if !replaceable.contains(orig_here) {
            return None;
        }
        expected_rj += e;
        actions.push(Action::Roll {
            slot: t.slot,
            target: t.bee,
            gifted: t.gifted,
            expected_rj: Some(e.round() as u64),
        });
        if let Some(m) = t.mutation {
            mutations_needed += 1;
            actions.push(Action::Mutate {
                slot: t.slot,
                mutation: m,
            });
        }
    }

    let _ = hive;

    Some(TransitionPlan {
        actions,
        swaps_used,
        expected_rj,
        mutations_needed,
    })
}

fn perform_swap(origin_at: &mut [u8; HIVE_SLOTS], pos_of: &mut [u8; HIVE_SLOTS], a: usize, b: usize) {
    let orig_a = origin_at[a];
    let orig_b = origin_at[b];
    origin_at[a] = orig_b;
    origin_at[b] = orig_a;
    pos_of[orig_a as usize] = b as u8;
    pos_of[orig_b as usize] = a as u8;
}

/// Apply a generated action list onto a cloned hive for testing/UI step-through.
/// Returns the resulting hive (assuming every RJ roll hits its target bee).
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