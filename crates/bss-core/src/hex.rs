use core::fmt;
use core::ops::{Add, BitAnd, BitOr, BitOrAssign, BitXor, Not, Sub};

pub const HIVE_COLS: u8 = 5;
pub const HIVE_ROWS: u8 = 10;
pub const HIVE_SLOTS: usize = (HIVE_COLS as usize) * (HIVE_ROWS as usize); // 50

/// Vertical stagger of flat-top hex columns (looking straight at the hive).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ColumnStagger {
    /// Columns 0, 2, 4 are lower; columns 1, 3 are shifted up by +0.5 hex.
    OddUp,
    /// Columns 0, 2, 4 are shifted up by +0.5 hex; columns 1, 3 are lower.
    EvenUp,
}

/// The active stagger used by Bee Swarm Simulator.
/// Confirmed from in-game hive screenshot: cols 2 and 4 are shifted UP -> OddUp.
pub const BSS_STAGGER: ColumnStagger = ColumnStagger::OddUp;

/// Axial hex coordinate (q = column left->right, r = slanted row).
/// Visual height (row=0 at bottom, increasing upward):
///   OddUp:  y = row + 0.5 * (q & 1)       => row = r + floor(q / 2)
///   EvenUp: y = row + 0.5 * (1 - (q & 1)) => row = r + floor((q + 1) / 2)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Axial {
    pub q: i8,
    pub r: i8,
}

impl Axial {
    pub const fn new(q: i8, r: i8) -> Self {
        Self { q, r }
    }

    pub const fn from_col_row(col: u8, row: u8, stagger: ColumnStagger) -> Self {
        let q = col as i8;
        let offset = match stagger {
            ColumnStagger::OddUp => q.div_euclid(2),
            ColumnStagger::EvenUp => (q + 1).div_euclid(2),
        };
        Self {
            q,
            r: (row as i8) - offset,
        }
    }

    pub const fn to_col_row(self, stagger: ColumnStagger) -> Option<(u8, u8)> {
        if self.q < 0 || self.q >= HIVE_COLS as i8 {
            return None;
        }
        let offset = match stagger {
            ColumnStagger::OddUp => self.q.div_euclid(2),
            ColumnStagger::EvenUp => (self.q + 1).div_euclid(2),
        };
        let row = self.r + offset;
        if row < 0 || row >= HIVE_ROWS as i8 {
            return None;
        }
        Some((self.q as u8, row as u8))
    }

    pub const fn to_slot(self, stagger: ColumnStagger) -> Option<Slot> {
        match self.to_col_row(stagger) {
            Some((col, row)) => Some(Slot::from_col_row_unchecked(col, row)),
            None => None,
        }
    }

    pub const fn step(self, dir: Dir) -> Self {
        let d = dir.delta();
        Self {
            q: self.q + d.q,
            r: self.r + d.r,
        }
    }

    pub const fn neighbors(self) -> [Axial; 6] {
        [
            self.step(Dir::N),
            self.step(Dir::NE),
            self.step(Dir::SE),
            self.step(Dir::S),
            self.step(Dir::SW),
            self.step(Dir::NW),
        ]
    }
}

impl Add for Axial {
    type Output = Self;
    fn add(self, rhs: Self) -> Self {
        Self::new(self.q + rhs.q, self.r + rhs.r)
    }
}

impl Sub for Axial {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self {
        Self::new(self.q - rhs.q, self.r - rhs.r)
    }
}

/// Six neighbor directions on a flat-top hex grid (y increases upward).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Dir {
    N,
    NE,
    SE,
    S,
    SW,
    NW,
}

impl Dir {
    pub const ALL: [Dir; 6] = [Dir::N, Dir::NE, Dir::SE, Dir::S, Dir::SW, Dir::NW];

    pub const fn delta(self) -> Axial {
        match self {
            Dir::N => Axial::new(0, 1),
            Dir::NE => Axial::new(1, 0),
            Dir::SE => Axial::new(1, -1),
            Dir::S => Axial::new(0, -1),
            Dir::SW => Axial::new(-1, 0),
            Dir::NW => Axial::new(-1, 1),
        }
    }
}

/// Flat slot index 0..50, ordered bottom-to-top, left-to-right:
/// index = row * 5 + col.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Slot(u8);

impl Slot {
    pub const fn new(index: u8) -> Option<Self> {
        if (index as usize) < HIVE_SLOTS {
            Some(Self(index))
        } else {
            None
        }
    }

    pub const fn from_col_row(col: u8, row: u8) -> Option<Self> {
        if col < HIVE_COLS && row < HIVE_ROWS {
            Some(Self(row * HIVE_COLS + col))
        } else {
            None
        }
    }

    const fn from_col_row_unchecked(col: u8, row: u8) -> Self {
        Self(row * HIVE_COLS + col)
    }

    pub const fn index(self) -> u8 {
        self.0
    }

    pub const fn col(self) -> u8 {
        self.0 % HIVE_COLS
    }

    pub const fn row(self) -> u8 {
        self.0 / HIVE_COLS
    }

    pub const fn bit(self) -> u64 {
        1u64 << self.0
    }

    pub const fn to_axial(self, stagger: ColumnStagger) -> Axial {
        Axial::from_col_row(self.col(), self.row(), stagger)
    }

    /// 1-based human coordinate like "c1r1" .. "c5r10".
    pub fn fmt_short(self) -> String {
        format!("c{}r{}", self.col() + 1, self.row() + 1)
    }

    pub fn all() -> impl Iterator<Item = Slot> {
        (0..HIVE_SLOTS as u8).map(Slot)
    }
}

impl fmt::Display for Slot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "c{}r{}", self.col() + 1, self.row() + 1)
    }
}

/// Bitboard representing any subset of the 50 hive slots.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct HiveMask(pub u64);

impl HiveMask {
    pub const EMPTY: Self = Self(0);
    pub const FULL: Self = Self((1u64 << HIVE_SLOTS) - 1);

    pub const fn from_slot(slot: Slot) -> Self {
        Self(slot.bit())
    }

    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub const fn len(self) -> u32 {
        self.0.count_ones()
    }

    pub const fn contains(self, slot: Slot) -> bool {
        (self.0 & slot.bit()) != 0
    }

    pub const fn intersects(self, other: Self) -> bool {
        (self.0 & other.0) != 0
    }

    pub const fn is_subset_of(self, other: Self) -> bool {
        (self.0 & other.0) == self.0
    }

    pub const fn with(self, slot: Slot) -> Self {
        Self(self.0 | slot.bit())
    }

    pub const fn without(self, slot: Slot) -> Self {
        Self(self.0 & !slot.bit())
    }

    pub fn iter(self) -> impl Iterator<Item = Slot> {
        let mut bits = self.0;
        core::iter::from_fn(move || {
            if bits == 0 {
                return None;
            }
            let idx = bits.trailing_zeros() as u8;
            bits &= bits - 1;
            Some(Slot(idx))
        })
    }

    /// Quick top-down ASCII view of the 5x10 grid for debugging.
    pub fn render_ascii(self, stagger: ColumnStagger) -> String {
        let mut out = String::new();
        let top_half = match stagger {
            ColumnStagger::OddUp => "  .  [X/O]  .  [X/O]  .  (cols 2,4 shifted UP)",
            ColumnStagger::EvenUp => "[X/O]  .  [X/O]  .  [X/O] (cols 1,3,5 shifted UP)",
        };
        out.push_str(top_half);
        out.push('\n');
        for row in (0..HIVE_ROWS).rev() {
            out.push_str(&format!("r{:>2} ", row + 1));
            for col in 0..HIVE_COLS {
                let s = Slot::from_col_row_unchecked(col, row);
                let ch = if self.contains(s) { '#' } else { '.' };
                out.push_str(&format!(" {ch} "));
            }
            out.push('\n');
        }
        out.push_str("     c1 c2 c3 c4 c5");
        out
    }
}

impl BitOr for HiveMask {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

impl BitOrAssign for HiveMask {
    fn bitor_assign(&mut self, rhs: Self) {
        self.0 |= rhs.0;
    }
}

impl BitAnd for HiveMask {
    type Output = Self;
    fn bitand(self, rhs: Self) -> Self {
        Self(self.0 & rhs.0)
    }
}

impl BitXor for HiveMask {
    type Output = Self;
    fn bitxor(self, rhs: Self) -> Self {
        Self(self.0 ^ rhs.0)
    }
}

impl Not for HiveMask {
    type Output = Self;
    fn not(self) -> Self {
        // Mask to 50 hive bits so unused upper bits (50..64) always stay 0.
        Self((!self.0) & Self::FULL.0)
    }
}

/// Generate every valid translation of a fixed polyhex shape inside the 5x10 hive.
/// Each returned entry contains `(mask, concrete_slots_in_shape_order)`.
/// No rotation and no mirroring (matches BSS Hive Combo rules).
pub fn shape_placements(shape: &[Axial], stagger: ColumnStagger) -> Vec<(HiveMask, Vec<Slot>)> {
    let mut out = Vec::new();
    for anchor_slot in Slot::all() {
        let anchor = anchor_slot.to_axial(stagger);
        let mut mask = HiveMask::EMPTY;
        let mut slots = Vec::with_capacity(shape.len());
        let mut ok = true;

        for &delta in shape {
            match (anchor + delta).to_slot(stagger) {
                Some(s) => {
                    mask |= HiveMask::from_slot(s);
                    slots.push(s);
                }
                None => {
                    ok = false;
                    break;
                }
            }
        }

        if ok {
            out.push((mask, slots));
        }
    }
    out
}