pub mod bee;
pub mod dsl;
pub mod hex;

pub use bee::{BeeColor, BeeId, BeeSlot, Hive, Mutation, Rarity};
pub use dsl::{Action, DslError, decode_hive, decode_plan, encode_hive, encode_plan, parse_slot};
pub use hex::{
    Axial, BSS_STAGGER, ColumnStagger, Dir, HIVE_COLS, HIVE_ROWS, HIVE_SLOTS, HiveMask, Slot,
    shape_placements,
};

#[cfg(test)]
mod tests {
    use super::*;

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
        assert!(!gifted_bar.matches_req(BeeId::Buoyant, true, Some(Mutation::AttackPct)));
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
}