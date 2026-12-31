pub mod bee;
pub mod combo;
pub mod dsl;
pub mod economy;
pub mod hex;
pub mod solver;

pub use bee::{BeeColor, BeeId, BeeSlot, Hive, Mutation, Rarity};
pub use combo::{ComboCatalog, ComboCell, ComboDef};
pub use dsl::{Action, DslError, decode_hive, decode_plan, encode_hive, encode_plan, parse_slot};
pub use economy::{DataError, EconomyData, PlayerBudget, RarityOdds, SwapperShopCurve};
pub use hex::{
    Axial, BSS_STAGGER, ColumnStagger, Dir, HIVE_COLS, HIVE_ROWS, HIVE_SLOTS, HiveMask, Slot,
    shape_placements,
};
pub use solver::{
    AutoReplacePolicy, CostBreakdown, DesiredBee, PlacedCombo, SolveError, SolveRequest,
    SolveSolution, SuggestedRemoval, simulate_plan, solve,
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
    fn mask_overlap_and_subset_ops() {
        let a = HiveMask::from_slot(Slot::from_col_row(0, 0).unwrap())
            | HiveMask::from_slot(Slot::from_col_row(0, 1).unwrap());
        let b = HiveMask::from_slot(Slot::from_col_row(0, 1).unwrap())
            | HiveMask::from_slot(Slot::from_col_row(1, 0).unwrap());
        let c = HiveMask::from_slot(Slot::from_col_row(4, 9).unwrap());

        assert!(a.intersects(b));
        assert!(!a.intersects(c));
        assert!((a & b).is_subset_of(a));
        assert!((a & b).len() == 1);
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
    fn gifted_and_mutation_matching_rules() {
        let normal = BeeSlot::new(BeeId::Buoyant, false);
        let gifted_bar = BeeSlot::new(BeeId::Buoyant, true).with_mutation(Mutation::AbilityRate);

        assert!(!normal.matches_req(BeeId::Buoyant, true, None));
        assert!(gifted_bar.matches_req(BeeId::Buoyant, false, None));
        assert!(gifted_bar.matches_req(BeeId::Buoyant, true, Some(Mutation::Any)));
        assert!(gifted_bar.matches_req(BeeId::Buoyant, true, Some(Mutation::AbilityRate)));
        assert!(!gifted_bar.matches_req(BeeId::Buoyant, true, Some(Mutation::Attack)));
    }

    #[test]
    fn hive_dsl_round_trip() {
        let mut hive = Hive::empty();
        hive.set(
            Slot::from_col_row(0, 9).unwrap(),
            Some(BeeSlot::new(BeeId::Tadpole, true).with_level(16)),
        );
        hive.set(
            Slot::from_col_row(2, 5).unwrap(),
            Some(
                BeeSlot::new(BeeId::Buoyant, true)
                    .with_mutation(Mutation::AbilityRate)
                    .with_level(16),
            ),
        );
        hive.set(
            Slot::from_col_row(4, 0).unwrap(),
            Some(BeeSlot::new(BeeId::Music, false)),
        );

        let encoded = encode_hive(&hive);
        assert!(encoded.starts_with("H1:TD*@16,.,.,.,./"));
        let decoded = decode_hive(&encoded).expect("valid DSL");
        assert_eq!(decoded, hive);
    }

    #[test]
    fn plan_dsl_round_trip() {
        let actions = vec![
            Action::Lock {
                slot: parse_slot("c2r10").unwrap(),
            },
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

        let text = encode_plan(&actions);
        let decoded = decode_plan(&text).expect("valid plan");
        assert_eq!(decoded, actions);
    }

    #[test]
    fn economy_data_loads_and_matches_bss_odds() {
        let econ = EconomyData::load(data_path("economy.json")).expect("valid economy.json");
        assert!(econ.expected_rj(BeeId::Basic, false).is_none());
        assert!(econ.expected_rj(BeeId::Tabby, false).is_none());

        let rj_music = econ.expected_rj(BeeId::Music, false).unwrap();
        assert!((rj_music - (8.0 / 0.03)).abs() < 1e-6);

        let rj_buoyant = econ.expected_rj(BeeId::Buoyant, false).unwrap();
        assert!((rj_buoyant - 150_000.0).abs() < 1e-3);

        let rj_gifted_buoyant = econ.expected_rj(BeeId::Buoyant, true).unwrap();
        assert!((rj_gifted_buoyant - 37_500_000.0).abs() < 1.0);

        let b0 = PlayerBudget::default();
        let b1 = PlayerBudget {
            free_swappers: 1,
            ..Default::default()
        };
        assert_eq!(econ.swappers_ticket_cost(3, b0), 30);
        assert_eq!(econ.swappers_ticket_cost(3, b1), 15);
    }

    #[test]
    fn combo_catalog_loads_and_detects_leafy_landmines() {
        let catalog = ComboCatalog::load(data_path("combos.json")).expect("valid combos.json");
        assert_eq!(catalog.combos.len(), 204);

        let leafy = catalog.by_id("leafy_landmines").unwrap();
        assert_eq!(leafy.placements(BSS_STAGGER).len(), 36);

        let cool = catalog.by_id("explosively_cool").unwrap();
        assert_eq!(cool.placements(BSS_STAGGER).len(), 28);

        let mut hive = Hive::empty();
        hive.set(
            Slot::from_col_row(1, 4).unwrap(),
            Some(BeeSlot::new(BeeId::Bomber, false)),
        );
        hive.set(
            Slot::from_col_row(1, 5).unwrap(),
            Some(BeeSlot::new(BeeId::Looker, true)),
        );
        hive.set(
            Slot::from_col_row(2, 5).unwrap(),
            Some(BeeSlot::new(BeeId::Rascal, false)),
        );

        let found = catalog.find_active_disjoint(&hive, BSS_STAGGER);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].0.id, "leafy_landmines");
    }

    #[test]
    fn active_disjoint_never_shares_a_bee_between_combos() {
        let catalog = ComboCatalog::load(data_path("combos.json")).unwrap();
        let mut hive = Hive::empty();
        for s in Slot::all() {
            hive.set(s, Some(BeeSlot::new(BeeId::Rascal, false)));
        }
        let active = catalog.find_active_disjoint(&hive, BSS_STAGGER);
        assert!(!active.is_empty());
        let mut used = HiveMask::EMPTY;
        for (_, mask, _) in active {
            assert!(!mask.intersects(used), "two active combos shared a bee!");
            used |= mask;
        }
    }

    #[test]
    fn solver_never_steals_a_bee_from_reserved_active_combo() {
        let econ = EconomyData::load(data_path("economy.json")).unwrap();
        let catalog = ComboCatalog::load(data_path("combos.json")).unwrap();
        let leafy = catalog.by_id("leafy_landmines").unwrap();
        let cool = catalog.by_id("explosively_cool").unwrap();

        // Build Leafy Landmines at c2r5(BM), c2r6(LK), c3r6(RS)
        // Plus put extra bees around so Explosively Cool COULD steal Bomber at c2r5 if allowed!
        let mut hive = Hive::empty();
        let reserved = HiveMask::from_slot(Slot::from_col_row(1, 4).unwrap())
            | HiveMask::from_slot(Slot::from_col_row(1, 5).unwrap())
            | HiveMask::from_slot(Slot::from_col_row(2, 5).unwrap());
        hive.set(Slot::from_col_row(1, 4).unwrap(), Some(BeeSlot::new(BeeId::Bomber, false)));
        hive.set(Slot::from_col_row(1, 5).unwrap(), Some(BeeSlot::new(BeeId::Looker, false)));
        hive.set(Slot::from_col_row(2, 5).unwrap(), Some(BeeSlot::new(BeeId::Rascal, false)));
        // Place Cool bees on both sides of c2r5's Bomber:
        hive.set(Slot::from_col_row(0, 5).unwrap(), Some(BeeSlot::new(BeeId::Cool, false)));
        hive.set(Slot::from_col_row(2, 4).unwrap(), Some(BeeSlot::new(BeeId::Cool, false)));
        // Extra replaceable slots completely disjoint from Leafy Landmines:
        for col in 0..4 {
            for row in 0..2 {
                hive.set(Slot::from_col_row(col, row).unwrap(), Some(BeeSlot::new(BeeId::Brave, false)));
            }
        }
        let replaceable = hive.occupied_mask() & !reserved;

        let sol = solve(&SolveRequest {
            hive: &hive,
            target_combos: vec![cool],
            desired_bees: vec![],
            locked_slots: HiveMask::EMPTY,
            reserved_slots: reserved,
            replaceable_slots: replaceable,
            must_remove_slots: HiveMask::EMPTY,
            budget: PlayerBudget::default(),
            economy: &econ,
            stagger: BSS_STAGGER,
            max_nodes: Some(100_000),
            time_limit_ms: Some(5_000),
            auto_replace: AutoReplacePolicy::disabled(),
        })
        .expect("should place Explosively Cool without touching Leafy Landmines");

        assert!(
            !sol.placements[0].mask.intersects(reserved),
            "target combo illegally reused a reserved bee from an active combo!"
        );
        let after = simulate_plan(&hive, &sol.actions, reserved, replaceable).unwrap();
        assert!(leafy.matches_at(
            &after,
            &[
                Slot::from_col_row(1, 4).unwrap(),
                Slot::from_col_row(1, 5).unwrap(),
                Slot::from_col_row(2, 5).unwrap(),
            ]
        ));
        assert!(cool.matches_at(&after, &sol.placements[0].slots));
    }

    #[test]
    fn solver_returns_immediately_for_existing_combo_on_full_hive() {
        let econ = EconomyData::load(data_path("economy.json")).unwrap();
        let catalog = ComboCatalog::load(data_path("combos.json")).unwrap();
        let leafy = catalog.by_id("leafy_landmines").unwrap();

        let mut hive = Hive::empty();
        for s in Slot::all() {
            hive.set(s, Some(BeeSlot::new(BeeId::Buoyant, true)));
        }
        hive.set(Slot::from_col_row(1, 4).unwrap(), Some(BeeSlot::new(BeeId::Bomber, false)));
        hive.set(Slot::from_col_row(1, 5).unwrap(), Some(BeeSlot::new(BeeId::Looker, false)));
        hive.set(Slot::from_col_row(2, 5).unwrap(), Some(BeeSlot::new(BeeId::Rascal, false)));

        let sol = solve(&SolveRequest {
            hive: &hive,
            target_combos: vec![leafy],
            desired_bees: vec![],
            locked_slots: HiveMask::EMPTY,
            reserved_slots: HiveMask::EMPTY,
            replaceable_slots: hive.occupied_mask(),
            must_remove_slots: HiveMask::EMPTY,
            budget: PlayerBudget::default(),
            economy: &econ,
            stagger: BSS_STAGGER,
            max_nodes: Some(50_000),
            time_limit_ms: Some(5_000),
            auto_replace: AutoReplacePolicy::disabled(),
        })
        .expect("must terminate instantaneously with 0 cost");

        assert_eq!(sol.cost.swaps_used, 0);
        assert_eq!(sol.cost.expected_rj, 0.0);
        assert!(!sol.timed_out);
        assert!(sol.nodes_explored < 100);
    }

    #[test]
    fn solver_finds_in_place_combo_at_zero_cost() {
        let econ = EconomyData::load(data_path("economy.json")).unwrap();
        let catalog = ComboCatalog::load(data_path("combos.json")).unwrap();
        let leafy = catalog.by_id("leafy_landmines").unwrap();

        let mut hive = Hive::empty();
        hive.set(Slot::from_col_row(1, 4).unwrap(), Some(BeeSlot::new(BeeId::Bomber, false)));
        hive.set(Slot::from_col_row(1, 5).unwrap(), Some(BeeSlot::new(BeeId::Looker, true)));
        hive.set(Slot::from_col_row(2, 5).unwrap(), Some(BeeSlot::new(BeeId::Rascal, false)));

        let sol = solve(&SolveRequest {
            hive: &hive,
            target_combos: vec![leafy],
            desired_bees: vec![],
            locked_slots: HiveMask::EMPTY,
            reserved_slots: HiveMask::EMPTY,
            replaceable_slots: HiveMask::EMPTY,
            must_remove_slots: HiveMask::EMPTY,
            budget: PlayerBudget::default(),
            economy: &econ,
            stagger: BSS_STAGGER,
            max_nodes: None,
            time_limit_ms: None,
            auto_replace: AutoReplacePolicy::disabled(),
        })
        .expect("should solve in place");

        assert_eq!(sol.cost.swaps_used, 0);
        assert_eq!(sol.cost.expected_rj, 0.0);
        assert!(sol.actions.is_empty());
    }

    #[test]
    fn solver_chooses_rj_over_paid_swapper_and_swap_when_free() {
        let econ = EconomyData::load(data_path("economy.json")).unwrap();
        let catalog = ComboCatalog::load(data_path("combos.json")).unwrap();
        let leafy = catalog.by_id("leafy_landmines").unwrap();

        let mut hive = Hive::empty();
        let s_bm = Slot::from_col_row(1, 4).unwrap();
        let s_lk = Slot::from_col_row(1, 5).unwrap();
        let s_rs = Slot::from_col_row(2, 5).unwrap();
        hive.set(s_bm, Some(BeeSlot::new(BeeId::Looker, false)));
        hive.set(s_lk, Some(BeeSlot::new(BeeId::Bomber, false)));
        hive.set(s_rs, Some(BeeSlot::new(BeeId::Rascal, false)));
        let replaceable = hive.occupied_mask();

        let sol_rj = solve(&SolveRequest {
            hive: &hive,
            target_combos: vec![leafy],
            desired_bees: vec![],
            locked_slots: HiveMask::EMPTY,
            reserved_slots: HiveMask::EMPTY,
            replaceable_slots: replaceable,
            must_remove_slots: HiveMask::EMPTY,
            budget: PlayerBudget::default(),
            economy: &econ,
            stagger: BSS_STAGGER,
            max_nodes: None,
            time_limit_ms: None,
            auto_replace: AutoReplacePolicy::disabled(),
        })
        .unwrap();
        assert_eq!(sol_rj.cost.swaps_used, 0);
        assert!(sol_rj.cost.expected_rj > 20.0 && sol_rj.cost.expected_rj < 30.0);

        let after_rj = simulate_plan(&hive, &sol_rj.actions, HiveMask::EMPTY, replaceable).unwrap();
        assert!(leafy.matches_at(&after_rj, &sol_rj.placements[0].slots));

        let sol_sw = solve(&SolveRequest {
            hive: &hive,
            target_combos: vec![leafy],
            desired_bees: vec![],
            locked_slots: HiveMask::EMPTY,
            reserved_slots: HiveMask::EMPTY,
            replaceable_slots: replaceable,
            must_remove_slots: HiveMask::EMPTY,
            budget: PlayerBudget {
                free_swappers: 1,
                ..Default::default()
            },
            economy: &econ,
            stagger: BSS_STAGGER,
            max_nodes: None,
            time_limit_ms: None,
            auto_replace: AutoReplacePolicy::disabled(),
        })
        .unwrap();
        assert_eq!(sol_sw.cost.swaps_used, 1);
        assert_eq!(sol_sw.cost.expected_rj, 0.0);

        let after_sw = simulate_plan(&hive, &sol_sw.actions, HiveMask::EMPTY, replaceable).unwrap();
        assert!(leafy.matches_at(&after_sw, &sol_sw.placements[0].slots));
    }

    #[test]
    fn solver_rescues_protected_mythic_before_rolling() {
        let econ = EconomyData::load(data_path("economy.json")).unwrap();
        let catalog = ComboCatalog::load(data_path("combos.json")).unwrap();
        let leafy = catalog.by_id("leafy_landmines").unwrap();

        let mut hive = Hive::empty();
        let s_bm = Slot::from_col_row(1, 4).unwrap();
        let s_lk = Slot::from_col_row(1, 5).unwrap();
        let s_rs = Slot::from_col_row(2, 5).unwrap();
        let s_spare = Slot::from_col_row(0, 0).unwrap();

        hive.set(s_bm, Some(BeeSlot::new(BeeId::Buoyant, true)));
        hive.set(s_lk, Some(BeeSlot::new(BeeId::Looker, false)));
        hive.set(s_rs, Some(BeeSlot::new(BeeId::Rascal, false)));
        hive.set(s_spare, Some(BeeSlot::new(BeeId::Hasty, false)));

        let replaceable = HiveMask::from_slot(s_spare);

        let sol = solve(&SolveRequest {
            hive: &hive,
            target_combos: vec![leafy],
            desired_bees: vec![],
            locked_slots: HiveMask::EMPTY,
            reserved_slots: HiveMask::EMPTY,
            replaceable_slots: replaceable,
            must_remove_slots: HiveMask::EMPTY,
            budget: PlayerBudget::default(),
            economy: &econ,
            stagger: BSS_STAGGER,
            max_nodes: None,
            time_limit_ms: None,
            auto_replace: AutoReplacePolicy::disabled(),
        })
        .expect("should rescue mythic and roll bomber");

        assert_eq!(sol.cost.swaps_used, 1);
        let after = simulate_plan(&hive, &sol.actions, HiveMask::EMPTY, replaceable)
            .expect("simulation must preserve protected mythic");
        assert!(leafy.matches_at(&after, &sol.placements[0].slots));
        assert_eq!(after.get(s_spare), Some(BeeSlot::new(BeeId::Buoyant, true)));
    }

    #[test]
    fn solver_packs_two_non_overlapping_combos() {
        let econ = EconomyData::load(data_path("economy.json")).unwrap();
        let catalog = ComboCatalog::load(data_path("combos.json")).unwrap();
        let leafy = catalog.by_id("leafy_landmines").unwrap();
        let cool = catalog.by_id("explosively_cool").unwrap();

        let mut hive = Hive::empty();
        for col in 0..4 {
            for row in 0..3 {
                let s = Slot::from_col_row(col, row).unwrap();
                hive.set(s, Some(BeeSlot::new(BeeId::Brave, false)));
            }
        }
        let replaceable = hive.occupied_mask();

        let sol = solve(&SolveRequest {
            hive: &hive,
            target_combos: vec![leafy, cool],
            desired_bees: vec![],
            locked_slots: HiveMask::EMPTY,
            reserved_slots: HiveMask::EMPTY,
            replaceable_slots: replaceable,
            must_remove_slots: HiveMask::EMPTY,
            budget: PlayerBudget::default(),
            economy: &econ,
            stagger: BSS_STAGGER,
            max_nodes: None,
            time_limit_ms: None,
            auto_replace: AutoReplacePolicy::disabled(),
        })
        .expect("should pack both combos without overlap");

        assert_eq!(sol.placements.len(), 2);
        assert!(!sol.placements[0].mask.intersects(sol.placements[1].mask));

        let after = simulate_plan(&hive, &sol.actions, HiveMask::EMPTY, replaceable).unwrap();
        for p in &sol.placements {
            let def = catalog.by_id(&p.combo_id).unwrap();
            assert!(def.matches_at(&after, &p.slots));
        }
    }

    #[test]
    fn solver_desired_bees_without_combos_overwrites_must_remove_first() {
        let econ = EconomyData::load(data_path("economy.json")).unwrap();
        let mut hive = Hive::empty();
        let s_del = Slot::from_col_row(0, 0).unwrap();
        let s_rep = Slot::from_col_row(1, 0).unwrap();
        let s_prot_mu = Slot::from_col_row(2, 0).unwrap();
        let s_prot_by = Slot::from_col_row(3, 0).unwrap();

        hive.set(s_del, Some(BeeSlot::new(BeeId::Brave, false)));
        hive.set(s_rep, Some(BeeSlot::new(BeeId::Bubble, false)));
        hive.set(s_prot_mu, Some(BeeSlot::new(BeeId::Music, false)));
        hive.set(s_prot_by, Some(BeeSlot::new(BeeId::Buoyant, true)));

        let must_remove = HiveMask::from_slot(s_del);
        let replaceable = HiveMask::from_slot(s_del) | HiveMask::from_slot(s_rep);

        let sol = solve(&SolveRequest {
            hive: &hive,
            target_combos: vec![],
            desired_bees: vec![DesiredBee::new(BeeId::Music, false, 2)],
            locked_slots: HiveMask::EMPTY,
            reserved_slots: HiveMask::EMPTY,
            replaceable_slots: replaceable,
            must_remove_slots: must_remove,
            budget: PlayerBudget::default(),
            economy: &econ,
            stagger: BSS_STAGGER,
            max_nodes: None,
            time_limit_ms: None,
            auto_replace: AutoReplacePolicy::disabled(),
        })
        .expect("should solve pure bee goal");

        assert_eq!(sol.cost.swaps_used, 0);
        assert_eq!(sol.actions.len(), 1);
        assert!(sol.remaining_removals.is_empty());

        let after = simulate_plan(&hive, &sol.actions, HiveMask::EMPTY, replaceable).unwrap();
        assert_eq!(after.get(s_del).unwrap().bee, BeeId::Music);
        assert_eq!(after.get(s_prot_mu).unwrap().bee, BeeId::Music);
        assert_eq!(
            after.get(s_prot_by),
            Some(BeeSlot::new(BeeId::Buoyant, true))
        );
    }

    #[test]
    fn solver_joint_combo_and_desired_bee_reuses_combo_looker() {
        let econ = EconomyData::load(data_path("economy.json")).unwrap();
        let catalog = ComboCatalog::load(data_path("combos.json")).unwrap();
        let leafy = catalog.by_id("leafy_landmines").unwrap();

        let mut hive = Hive::empty();
        for col in 0..3 {
            for row in 0..2 {
                hive.set(
                    Slot::from_col_row(col, row).unwrap(),
                    Some(BeeSlot::new(BeeId::Brave, false)),
                );
            }
        }
        let replaceable = hive.occupied_mask();

        let sol = solve(&SolveRequest {
            hive: &hive,
            target_combos: vec![leafy],
            desired_bees: vec![
                DesiredBee::new(BeeId::Looker, false, 1),
                DesiredBee::new(BeeId::Music, false, 1),
            ],
            locked_slots: HiveMask::EMPTY,
            reserved_slots: HiveMask::EMPTY,
            replaceable_slots: replaceable,
            must_remove_slots: HiveMask::EMPTY,
            budget: PlayerBudget::default(),
            economy: &econ,
            stagger: BSS_STAGGER,
            max_nodes: None,
            time_limit_ms: None,
            auto_replace: AutoReplacePolicy::disabled(),
        })
        .expect("should solve joint combo + bees");

        assert_eq!(sol.actions.len(), 4);
        let after = simulate_plan(&hive, &sol.actions, HiveMask::EMPTY, replaceable).unwrap();
        assert!(leafy.matches_at(&after, &sol.placements[0].slots));
        assert!(after.count_bee(BeeId::Looker) >= 1);
        assert!(after.count_bee(BeeId::Music) >= 1);
    }

    #[test]
    fn solver_never_reuses_must_remove_slot_as_source() {
        let econ = EconomyData::load(data_path("economy.json")).unwrap();
        let catalog = ComboCatalog::load(data_path("combos.json")).unwrap();
        let leafy = catalog.by_id("leafy_landmines").unwrap();

        let mut hive = Hive::empty();
        let s_bm = Slot::from_col_row(1, 4).unwrap();
        let s_lk = Slot::from_col_row(1, 5).unwrap();
        let s_rs = Slot::from_col_row(2, 5).unwrap();
        hive.set(s_bm, Some(BeeSlot::new(BeeId::Bomber, false)));
        hive.set(s_lk, Some(BeeSlot::new(BeeId::Looker, false)));
        hive.set(s_rs, Some(BeeSlot::new(BeeId::Rascal, false)));

        let must_remove = HiveMask::from_slot(s_bm);
        let sol = solve(&SolveRequest {
            hive: &hive,
            target_combos: vec![leafy],
            desired_bees: vec![],
            locked_slots: HiveMask::EMPTY,
            reserved_slots: HiveMask::EMPTY,
            replaceable_slots: HiveMask::EMPTY,
            must_remove_slots: must_remove,
            budget: PlayerBudget::default(),
            economy: &econ,
            stagger: BSS_STAGGER,
            max_nodes: None,
            time_limit_ms: None,
            auto_replace: AutoReplacePolicy::disabled(),
        })
        .expect("must re-roll bomber");

        assert_eq!(sol.actions.len(), 1);
        assert!(sol.remaining_removals.is_empty());
        let after = simulate_plan(&hive, &sol.actions, HiveMask::EMPTY, must_remove).unwrap();
        assert!(leafy.matches_at(&after, &sol.placements[0].slots));
    }
    #[test]
    fn solver_auto_suggests_cheap_rare_over_mythic_and_event() {
        let econ = EconomyData::load(data_path("economy.json")).unwrap();
        let catalog = ComboCatalog::load(data_path("combos.json")).unwrap();
        let leafy = catalog.by_id("leafy_landmines").unwrap();

        let mut hive = Hive::empty();
        // Unmarked bees only! No user `replaceable_slots` specified.
        let s_bm = Slot::from_col_row(1, 4).unwrap();
        let s_lk = Slot::from_col_row(1, 5).unwrap();
        let s_rs = Slot::from_col_row(2, 5).unwrap();
        hive.set(s_bm, Some(BeeSlot::new(BeeId::Brave, false))); // cheap unmarked Rare (13M)
        hive.set(s_lk, Some(BeeSlot::new(BeeId::Looker, false)));
        hive.set(s_rs, Some(BeeSlot::new(BeeId::Rascal, false)));
        hive.set(
            Slot::from_col_row(0, 0).unwrap(),
            Some(BeeSlot::new(BeeId::Buoyant, true)), // protected Mythic
        );
        hive.set(
            Slot::from_col_row(0, 1).unwrap(),
            Some(BeeSlot::new(BeeId::Tabby, false)), // irreplaceable Event
        );

        // Strict mode: fails cleanly because nothing is marked replaceable.
        let strict = solve(&SolveRequest {
            hive: &hive,
            target_combos: vec![leafy],
            desired_bees: vec![],
            locked_slots: HiveMask::EMPTY,
            reserved_slots: HiveMask::EMPTY,
            replaceable_slots: HiveMask::EMPTY,
            must_remove_slots: HiveMask::EMPTY,
            auto_replace: AutoReplacePolicy::disabled(),
            budget: PlayerBudget::default(),
            economy: &econ,
            stagger: BSS_STAGGER,
            max_nodes: None,
            time_limit_ms: Some(5_000),
        });
        assert!(strict.is_err());

        // Auto-replace up to Epic: cleanly suggests sacrificing ONLY the cheap Brave bee!
        let smart = solve(&SolveRequest {
            hive: &hive,
            target_combos: vec![leafy],
            desired_bees: vec![],
            locked_slots: HiveMask::EMPTY,
            reserved_slots: HiveMask::EMPTY,
            replaceable_slots: HiveMask::EMPTY,
            must_remove_slots: HiveMask::EMPTY,
            auto_replace: AutoReplacePolicy::up_to(Rarity::Epic),
            budget: PlayerBudget::default(),
            economy: &econ,
            stagger: BSS_STAGGER,
            max_nodes: None,
            time_limit_ms: Some(5_000),
        })
        .expect("should auto-suggest replacing Brave bee");

        assert_eq!(smart.suggested_removals.len(), 1);
        assert_eq!(smart.suggested_removals[0].slot, s_bm);
        assert_eq!(smart.suggested_removals[0].bee, BeeId::Brave);

        let after = simulate_plan(
            &hive,
            &smart.actions,
            HiveMask::EMPTY,
            smart.effective_replaceable,
        )
        .unwrap();
        assert!(leafy.matches_at(&after, &smart.placements[0].slots));
        assert_eq!(
            after.get(Slot::from_col_row(0, 0).unwrap()),
            Some(BeeSlot::new(BeeId::Buoyant, true))
        );
        assert_eq!(
            after.get(Slot::from_col_row(0, 1).unwrap()),
            Some(BeeSlot::new(BeeId::Tabby, false))
        );
    }
}