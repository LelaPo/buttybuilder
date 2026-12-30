use core::fmt;

use crate::hex::{HIVE_SLOTS, HiveMask, Slot};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Rarity {
    Common,
    Rare,
    Epic,
    Legendary,
    Mythic,
    Event,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BeeColor {
    Colorless,
    Red,
    Blue,
}

macro_rules! define_bees {
    ($( $variant:ident => ($code:literal, $name:literal, $rarity:ident, $color:ident) ),* $(,)?) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        #[repr(u8)]
        pub enum BeeId {
            $( $variant, )*
        }

        impl BeeId {
            pub const ALL: &'static [BeeId] = &[
                $( Self::$variant, )*
            ];

            pub const fn code(self) -> &'static str {
                match self {
                    $( Self::$variant => $code, )*
                }
            }

            pub const fn name(self) -> &'static str {
                match self {
                    $( Self::$variant => $name, )*
                }
            }

            pub const fn rarity(self) -> Rarity {
                match self {
                    $( Self::$variant => Rarity::$rarity, )*
                }
            }

            pub const fn color(self) -> BeeColor {
                match self {
                    $( Self::$variant => BeeColor::$color, )*
                }
            }

            pub fn from_code(code: &str) -> Option<Self> {
                match code {
                    $( $code => Some(Self::$variant), )*
                    _ => None,
                }
            }
        }
    };
}

// All 46 playable bees in Bee Swarm Simulator.
define_bees! {
    // Common (1)
    Basic     => ("BS", "Basic Bee",     Common,    Colorless),

    // Rare (9)
    Bomber    => ("BM", "Bomber Bee",    Rare,      Colorless),
    Brave     => ("BR", "Brave Bee",     Rare,      Colorless),
    Bumble    => ("BU", "Bumble Bee",    Rare,      Blue),
    Cool      => ("CO", "Cool Bee",      Rare,      Blue),
    Hasty     => ("HA", "Hasty Bee",     Rare,      Colorless),
    Looker    => ("LK", "Looker Bee",    Rare,      Colorless),
    Rad       => ("RA", "Rad Bee",       Rare,      Red),
    Rascal    => ("RS", "Rascal Bee",    Rare,      Red),
    Stubborn  => ("ST", "Stubborn Bee",  Rare,      Colorless),

    // Epic (11)
    Bubble    => ("BB", "Bubble Bee",    Epic,      Blue),
    Bucko     => ("BK", "Bucko Bee",     Epic,      Blue),
    Commander => ("CM", "Commander Bee", Epic,      Colorless),
    Demo      => ("DM", "Demo Bee",      Epic,      Colorless),
    Exhausted => ("EX", "Exhausted Bee", Epic,      Colorless),
    Fire      => ("FI", "Fire Bee",      Epic,      Red),
    Frosty    => ("FR", "Frosty Bee",    Epic,      Blue),
    Honey     => ("HN", "Honey Bee",     Epic,      Colorless),
    Rage      => ("RG", "Rage Bee",      Epic,      Red),
    Riley     => ("RL", "Riley Bee",     Epic,      Red),
    Shocked   => ("SH", "Shocked Bee",   Epic,      Colorless),

    // Legendary (8)
    Baby      => ("BA", "Baby Bee",      Legendary, Colorless),
    Carpenter => ("CP", "Carpenter Bee", Legendary, Colorless),
    Demon     => ("DN", "Demon Bee",     Legendary, Red),
    Diamond   => ("DI", "Diamond Bee",   Legendary, Blue),
    Lion      => ("LI", "Lion Bee",      Legendary, Colorless),
    Music     => ("MU", "Music Bee",     Legendary, Colorless),
    Ninja     => ("NJ", "Ninja Bee",     Legendary, Blue),
    Shy       => ("SY", "Shy Bee",       Legendary, Red),

    // Mythic (6)
    Buoyant   => ("BY", "Buoyant Bee",   Mythic,    Blue),
    Fuzzy     => ("FZ", "Fuzzy Bee",     Mythic,    Colorless),
    Precise   => ("PR", "Precise Bee",   Mythic,    Red),
    Spicy     => ("SP", "Spicy Bee",     Mythic,    Red),
    Tadpole   => ("TD", "Tadpole Bee",   Mythic,    Blue),
    Vector    => ("VC", "Vector Bee",    Mythic,    Colorless),

    // Event (11)
    Bear      => ("BE", "Bear Bee",      Event,     Colorless),
    Cobalt    => ("CB", "Cobalt Bee",    Event,     Blue),
    Crimson   => ("CR", "Crimson Bee",   Event,     Red),
    Digital   => ("DG", "Digital Bee",   Event,     Colorless),
    Festive   => ("FE", "Festive Bee",   Event,     Red),
    Gummy     => ("GM", "Gummy Bee",     Event,     Colorless),
    Photon    => ("PH", "Photon Bee",    Event,     Colorless),
    Puppy     => ("PU", "Puppy Bee",     Event,     Colorless),
    Tabby     => ("TB", "Tabby Bee",     Event,     Colorless),
    Vicious   => ("VI", "Vicious Bee",   Event,     Blue),
    Windy     => ("WN", "Windy Bee",     Event,     Colorless),
}

impl fmt::Display for BeeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

/// The 8 real BSS hive-combo mutation types (plus Any wildcard).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Mutation {
    AbilityRate,
    Attack,
    ConvertRate,
    CriticalChance,
    Energy,
    GatherAmount,
    InstantConversion,
    Movespeed,
    Any,
}

impl Mutation {
    pub const fn code(self) -> &'static str {
        match self {
            Self::AbilityRate => "b",
            Self::Attack => "a",
            Self::ConvertRate => "c",
            Self::CriticalChance => "cc",
            Self::Energy => "e",
            Self::GatherAmount => "g",
            Self::InstantConversion => "ic",
            Self::Movespeed => "ms",
            Self::Any => "?",
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::AbilityRate => "Ability Rate",
            Self::Attack => "Attack",
            Self::ConvertRate => "Convert Rate",
            Self::CriticalChance => "Critical Chance",
            Self::Energy => "Energy",
            Self::GatherAmount => "Gather Amount",
            Self::InstantConversion => "Instant Conversion",
            Self::Movespeed => "Movespeed",
            Self::Any => "Any",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "b" => Some(Self::AbilityRate),
            "a" | "a%" | "a+" => Some(Self::Attack),
            "c" | "c%" | "c+" => Some(Self::ConvertRate),
            "cc" => Some(Self::CriticalChance),
            "e" => Some(Self::Energy),
            "g" | "g%" | "g+" => Some(Self::GatherAmount),
            "ic" => Some(Self::InstantConversion),
            "ms" => Some(Self::Movespeed),
            "?" => Some(Self::Any),
            _ => None,
        }
    }

    /// Does `self` satisfy a combo mutation requirement `req`?
    pub const fn satisfies(self, req: Mutation) -> bool {
        matches!((self, req), (_, Mutation::Any))
            || matches!((self, req), (a, b) if a as u8 == b as u8)
    }
}

/// A bee occupying a single hive slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BeeSlot {
    pub bee: BeeId,
    pub gifted: bool,
    pub mutation: Option<Mutation>,
    pub level: Option<u8>,
}

impl BeeSlot {
    pub const fn new(bee: BeeId, gifted: bool) -> Self {
        Self {
            bee,
            gifted,
            mutation: None,
            level: None,
        }
    }

    pub const fn with_mutation(mut self, mutation: Mutation) -> Self {
        self.mutation = Some(mutation);
        self
    }

    pub const fn with_level(mut self, level: u8) -> Self {
        self.level = Some(level);
        self
    }

    /// Matches BSS combo rule:
    /// - gifted satisfies normal (not vice versa)
    /// - required mutation must match (if specified)
    pub const fn matches_req(
        self,
        req_bee: BeeId,
        req_gifted: bool,
        req_mutation: Option<Mutation>,
    ) -> bool {
        if self.bee as u8 != req_bee as u8 {
            return false;
        }
        if req_gifted && !self.gifted {
            return false;
        }
        match req_mutation {
            None => true,
            Some(rm) => match self.mutation {
                Some(m) => m.satisfies(rm),
                None => false,
            },
        }
    }
}

/// Full 50-slot hive state (None = empty/unowned slot).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hive {
    slots: [Option<BeeSlot>; HIVE_SLOTS],
}

impl Default for Hive {
    fn default() -> Self {
        Self::empty()
    }
}

impl Hive {
    pub const fn empty() -> Self {
        Self {
            slots: [None; HIVE_SLOTS],
        }
    }

    pub const fn get(&self, slot: Slot) -> Option<BeeSlot> {
        self.slots[slot.index() as usize]
    }

    pub const fn set(&mut self, slot: Slot, value: Option<BeeSlot>) {
        self.slots[slot.index() as usize] = value;
    }

    pub fn swap(&mut self, a: Slot, b: Slot) {
        self.slots.swap(a.index() as usize, b.index() as usize);
    }

    pub fn occupied_mask(&self) -> HiveMask {
        let mut bits = 0u64;
        for (i, s) in self.slots.iter().enumerate() {
            if s.is_some() {
                bits |= 1u64 << i;
            }
        }
        HiveMask(bits)
    }

    pub fn count_bee(&self, bee: BeeId) -> usize {
        self.slots
            .iter()
            .filter(|s| matches!(s, Some(bs) if bs.bee == bee))
            .count()
    }

    pub fn mask_of(&self, bee: BeeId) -> HiveMask {
        let mut bits = 0u64;
        for (i, s) in self.slots.iter().enumerate() {
            if matches!(s, Some(bs) if bs.bee == bee) {
                bits |= 1u64 << i;
            }
        }
        HiveMask(bits)
    }

    pub fn iter(&self) -> impl Iterator<Item = (Slot, Option<BeeSlot>)> + '_ {
        Slot::all().map(move |s| (s, self.get(s)))
    }
}