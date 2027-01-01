pub mod advisor;
pub mod bee;
pub mod combo;
pub mod dsl;
pub mod economy;
pub mod hex;
pub mod solver;

pub use advisor::{AdviceRequest, AdviceVerdict, ComboAdviceOption, LostBeeInfo, advise_combo};
pub use bee::{BeeColor, BeeId, BeeSlot, Hive, Mutation, Rarity};
pub use combo::{ComboCatalog, ComboCell, ComboDef};
pub use dsl::{Action, DslError, decode_hive, decode_plan, encode_hive, encode_plan, parse_slot};
pub use economy::{DataError, EconomyData, PlayerBudget, RarityOdds, SwapperShopCurve};
pub use hex::{
    Axial, BSS_STAGGER, ColumnStagger, Dir, HIVE_COLS, HIVE_ROWS, HIVE_SLOTS, HiveMask, Slot,
    shape_placements,
};
pub use solver::{
    CostBreakdown, DesiredBee, MutationTodo, PlacedCombo, RemoveBee, RemovedBeeInfo, SolveError,
    SolveRequest, SolveSolution, simulate_plan, solve,
};

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn data_path(name: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("data")
            .join(name)
    }

    fn base_req<'a>(hive: &'a Hive, econ: &'a EconomyData) -> SolveRequest<'a> {
        SolveRequest {
            hive,
            target_combos: vec![],
            desired_bees: vec![],
            locked_slots: HiveMask::EMPTY,
            reserved_slots: HiveMask::EMPTY,
            replaceable_slots: HiveMask::EMPTY,
            must_remove_slots: HiveMask::EMPTY,
            remove_bees: vec![],
            budget: PlayerBudget::default(),
            economy: econ,
            stagger: BSS_STAGGER,
            max_nodes: None,
            time_limit_ms: Some(5_000),
        }
    }

    #[test]
    fn slot_axial_round_trip() {
        for stagger in [ColumnStagger::OddUp, ColumnStagger::EvenUp] {
            for slot in Slot::all() {
                let ax = slot.to_axial(stagger);
                assert_eq!(ax.to_slot(stagger), Some(slot));
            }
        }
    }

    #[test]
    fn full_mask_has_50_slots() {
        assert_eq!(HiveMask::FULL.len(), 50);
        assert_eq!(HiveMask::FULL.iter().count(), 50);
        assert!(HiveMask::EMPTY.is_empty());
    }

    #[test]
    fn all_six_directions_are_invertible() {
        let origin = Axial::new(2, 4);
        let pairs = [(Dir::N, Dir::S), (Dir::NE, Dir::SW), (Dir::SE, Dir::NW)];
        for (a, b) in pairs {
            assert_eq!(origin.step(a).step(b), origin);
            assert_eq!(origin.step(b).step(a), origin);
        }
    }

    #[test]
    fn leafy_landmines_has_36_placements() {
        let shape = [Axial::new(0, 0), Axial::new(0, 1), Axial::new(1, 0)];
        for stagger in [ColumnStagger::OddUp, ColumnStagger::EvenUp] {
            let placements = shape_placements(&shape, stagger);
            assert_eq!(placements.len(), 36);
            assert!(placements.iter().all(|(m, s)| m.len() == 3 && s.len() == 3));
        }
    }

    #[test]
    fn explosively_cool_placement_count_depends_on_stagger() {
        let shape = [Axial::new(0, 0), Axial::new(1, -1), Axial::new(2, -1)];
        assert_eq!(shape_placements(&shape, ColumnStagger::OddUp).len(), 28);
        assert_eq!(shape_placements(&shape, ColumnStagger::EvenUp).len(), 29);
    }

    #[test]
    fn all_46_bee_codes_are_unique() {
        use std::collections::HashSet;
        assert_eq!(BeeId::ALL.len(), 46);
        let mut seen = HashSet::new();
        for &bee in BeeId::ALL {
            assert!(seen.insert(bee.code()), "duplicate code {}", bee.code());
            assert_eq!(BeeId::from_code(bee.code()), Some(bee));
        }
    }

    #[test]
    fn simulate_plan_rj_preserves_slot_level() {
        let mut hive = Hive::empty();
        let s = Slot::from_col_row(0, 0).unwrap();
        hive.set(
            s,
            Some(
                BeeSlot::new(BeeId::Buoyant, true)
                    .with_mutation(Mutation::AbilityRate)
                    .with_level(17),
            ),
        );
        let actions = vec![Action::Roll {
            slot: s,
            target: BeeId::Bumble,
            gifted: false,
            expected_rj: Some(13),
        }];
        let after =
            simulate_plan(&hive, &actions, HiveMask::EMPTY, HiveMask::from_slot(s)).unwrap();
        let bs = after.get(s).unwrap();
        assert_eq!(bs.bee, BeeId::Bumble);
        assert!(!bs.gifted);
        assert_eq!(bs.mutation, None);
        assert_eq!(bs.level, Some(17)); // level stays tied to the hive slot!
    }

    #[test]
    fn advisor_prefers_duplicates_and_warns_on_unique_gifted_and_event() {
        let catalog = ComboCatalog::load(data_path("combos.json")).unwrap();
        let leafy = catalog.by_id("leafy_landmines").unwrap();

        let mut hive = Hive::empty();
        // Option A (c1r1, c1r2, c2r1): 3 duplicate ungifted Buoyants (SAFE!)
        hive.set(Slot::from_col_row(0, 0).unwrap(), Some(BeeSlot::new(BeeId::Buoyant, false)));
        hive.set(Slot::from_col_row(0, 1).unwrap(), Some(BeeSlot::new(BeeId::Buoyant, false)));
        hive.set(Slot::from_col_row(1, 0).unwrap(), Some(BeeSlot::new(BeeId::Buoyant, false)));
        // Option B (c4r8, c4r9, c5r9): Event + unique Gifted Basic!
        hive.set(Slot::from_col_row(3, 7).unwrap(), Some(BeeSlot::new(BeeId::Tabby, true)));
        hive.set(Slot::from_col_row(3, 8).unwrap(), Some(BeeSlot::new(BeeId::Basic, true)));
        hive.set(Slot::from_col_row(4, 8).unwrap(), Some(BeeSlot::new(BeeId::Buoyant, false)));

        let options = advise_combo(&AdviceRequest {
            hive: &hive,
            combo: leafy,
            locked_slots: HiveMask::EMPTY,
            reserved_slots: HiveMask::EMPTY,
            stagger: BSS_STAGGER,
            limit: 5,
        });
        assert!(!options.is_empty());
        assert_eq!(options[0].verdict, AdviceVerdict::SafeDuplicates);
        assert_eq!(
            options[0].slots,
            vec![
                Slot::from_col_row(0, 0).unwrap(),
                Slot::from_col_row(0, 1).unwrap(),
                Slot::from_col_row(1, 0).unwrap(),
            ]
        );
        // The Event option must be ranked worst.
        let worst = options.last().unwrap();
        assert_eq!(worst.verdict, AdviceVerdict::CriticalEvent);
    }

    #[test]
    fn hive_and_plan_dsl_round_trip() {
        let mut hive = Hive::empty();
        hive.set(
            Slot::from_col_row(0, 9).unwrap(),
            Some(BeeSlot::new(BeeId::Tadpole, true).with_level(16)),
        );
        let enc = encode_hive(&hive);
        assert_eq!(decode_hive(&enc).unwrap(), hive);

        let actions = vec![
            Action::Swap {
                a: parse_slot("c3r6").unwrap(),
                b: parse_slot("c4r5").unwrap(),
            },
            Action::Roll {
                slot: parse_slot("c1r1").unwrap(),
                target: BeeId::Music,
                gifted: false,
                expected_rj: Some(267),
            },
            Action::Mutate {
                slot: parse_slot("c3r6").unwrap(),
                mutation: Mutation::AbilityRate,
            },
        ];
        assert_eq!(decode_plan(&encode_plan(&actions)).unwrap(), actions);
    }

    #[test]
    fn combo_catalog_has_204_and_active_disjoint_never_overlaps() {
        let catalog = ComboCatalog::load(data_path("combos.json")).unwrap();
        assert_eq!(catalog.combos.len(), 204);

        let mut hive = Hive::empty();
        for s in Slot::all() {
            hive.set(s, Some(BeeSlot::new(BeeId::Rascal, false)));
        }
        let active = catalog.find_active_disjoint(&hive, BSS_STAGGER);
        let mut used = HiveMask::EMPTY;
        for (_, mask, _) in active {
            assert!(!mask.intersects(used));
            used |= mask;
        }
    }

    #[test]
    fn solver_swaps_unmutated_bee_and_emits_mutate_for_mutation_combo() {
        let econ = EconomyData::load(data_path("economy.json")).unwrap();
        let catalog = ComboCatalog::load(data_path("combos.json")).unwrap();
        let flow = catalog.by_id("flow_state").unwrap();

        let mut hive = Hive::empty();
        hive.set(Slot::from_col_row(0, 5).unwrap(), Some(BeeSlot::new(BeeId::Music, true)));
        hive.set(Slot::from_col_row(1, 4).unwrap(), Some(BeeSlot::new(BeeId::Commander, true)));
        hive.set(Slot::from_col_row(2, 4).unwrap(), Some(BeeSlot::new(BeeId::Looker, true)));

        let mut req = base_req(&hive, &econ);
        req.target_combos = vec![flow];
        let sol = solve(&req).unwrap();
        assert_eq!(sol.cost.mutations_needed, 3);
        let after = simulate_plan(&hive, &sol.actions, HiveMask::EMPTY, sol.effective_replaceable).unwrap();
        assert!(flow.matches_at(&after, &sol.placements[0].slots));
    }

    #[test]
    fn solver_remove_by_bee_type_prefers_ungifted_over_gifted() {
        let econ = EconomyData::load(data_path("economy.json")).unwrap();
        let mut hive = Hive::empty();
        hive.set(Slot::from_col_row(0, 0).unwrap(), Some(BeeSlot::new(BeeId::Buoyant, true).with_level(16)));
        hive.set(Slot::from_col_row(1, 0).unwrap(), Some(BeeSlot::new(BeeId::Buoyant, false).with_level(16)));
        hive.set(Slot::from_col_row(2, 0).unwrap(), Some(BeeSlot::new(BeeId::Buoyant, false).with_level(15)));
        hive.set(Slot::from_col_row(3, 0).unwrap(), Some(BeeSlot::new(BeeId::Buoyant, true).with_level(16)));

        let mut req = base_req(&hive, &econ);
        req.remove_bees = vec![RemoveBee::new(BeeId::Buoyant, 2)];
        let sol = solve(&req).unwrap();
        assert_eq!(sol.removed_by_type.len(), 2);
        assert!(sol.removed_by_type.iter().all(|r| !r.gifted));
    }

    #[test]
    fn solver_never_steals_reserved_combo_bee() {
        let econ = EconomyData::load(data_path("economy.json")).unwrap();
        let catalog = ComboCatalog::load(data_path("combos.json")).unwrap();
        let cool = catalog.by_id("explosively_cool").unwrap();

        let mut hive = Hive::empty();
        let reserved = HiveMask::from_slot(Slot::from_col_row(1, 4).unwrap())
            | HiveMask::from_slot(Slot::from_col_row(1, 5).unwrap())
            | HiveMask::from_slot(Slot::from_col_row(2, 5).unwrap());
        hive.set(Slot::from_col_row(1, 4).unwrap(), Some(BeeSlot::new(BeeId::Bomber, false)));
        hive.set(Slot::from_col_row(1, 5).unwrap(), Some(BeeSlot::new(BeeId::Looker, false)));
        hive.set(Slot::from_col_row(2, 5).unwrap(), Some(BeeSlot::new(BeeId::Rascal, false)));
        hive.set(Slot::from_col_row(0, 5).unwrap(), Some(BeeSlot::new(BeeId::Cool, false)));
        hive.set(Slot::from_col_row(2, 4).unwrap(), Some(BeeSlot::new(BeeId::Cool, false)));
        for col in 0..4 {
            for row in 0..2 {
                hive.set(Slot::from_col_row(col, row).unwrap(), Some(BeeSlot::new(BeeId::Brave, false)));
            }
        }
        let mut req = base_req(&hive, &econ);
        req.target_combos = vec![cool];
        req.reserved_slots = reserved;
        req.replaceable_slots = hive.occupied_mask() & !reserved;
        let sol = solve(&req).unwrap();
        assert!(!sol.placements[0].mask.intersects(reserved));
    }
}