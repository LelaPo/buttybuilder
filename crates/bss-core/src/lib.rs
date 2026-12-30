pub mod hex;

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
        let pairs = [
            (Dir::N, Dir::S),
            (Dir::NE, Dir::SW),
            (Dir::SE, Dir::NW),
        ];
        for (a, b) in pairs {
            assert_eq!(origin.step(a).step(b), origin);
            assert_eq!(origin.step(b).step(a), origin);
        }
    }

    #[test]
    fn leafy_landmines_has_36_placements() {
        // Looker above Bomber, Rascal to the right between them:
        // Bomber=(0,0), Looker=N=(0,1), Rascal=NE=(1,0)
        let shape = [Axial::new(0, 0), Axial::new(0, 1), Axial::new(1, 0)];
        for stagger in [ColumnStagger::OddUp, ColumnStagger::EvenUp] {
            let placements = shape_placements(&shape, stagger);
            assert_eq!(placements.len(), 36);
            assert!(placements.iter().all(|(m, s)| m.len() == 3 && s.len() == 3));
        }
    }

    #[test]
    fn explosively_cool_placement_count_depends_on_stagger() {
        // V-shape: Cool=(0,0), Bomber=SE=(1,-1), Cool=SE+NE=(2,-1)
        let shape = [Axial::new(0, 0), Axial::new(1, -1), Axial::new(2, -1)];
        let odd_up = shape_placements(&shape, ColumnStagger::OddUp);
        let even_up = shape_placements(&shape, ColumnStagger::EvenUp);
        assert_eq!(odd_up.len(), 28);
        assert_eq!(even_up.len(), 29);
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
}