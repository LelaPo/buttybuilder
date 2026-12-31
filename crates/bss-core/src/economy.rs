use core::fmt;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::bee::{BeeId, Rarity};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RarityOdds {
    pub rare: f64,
    pub epic: f64,
    pub legendary: f64,
    pub mythic: f64,
}

impl RarityOdds {
    pub fn sum(&self) -> f64 {
        self.rare + self.epic + self.legendary + self.mythic
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwapperShopCurve {
    pub initial_ticket_cost: u64,
    pub step_ticket_cost: u64,
    pub max_ticket_cost: u64,
}

impl SwapperShopCurve {
    /// Total ticket cost to buy `count` swappers starting from `already_bought` purchases.
    pub fn total_tickets(&self, already_bought: u64, count: u64) -> u64 {
        let mut total = 0u64;
        for i in 0..count {
            let price = self
                .initial_ticket_cost
                .saturating_add((already_bought + i).saturating_mul(self.step_ticket_cost))
                .min(self.max_ticket_cost);
            total = total.saturating_add(price);
        }
        total
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EconomyData {
    pub schema_version: u32,
    pub rj_honey_cost: f64,
    pub ticket_honey_equiv: f64,
    pub rarity_odds: RarityOdds,
    pub gifted_chance: f64,
    pub mutation_chance: f64,
    pub radioactive_mutation_chance: f64,
    pub swapper_shop: SwapperShopCurve,
}

/// Player's personal inventory/pricing context for a single optimization run.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PlayerBudget {
    /// Free Slot-Swappers already in inventory (cost 0 tickets).
    pub free_swappers: u64,
    /// How many swappers have already been bought from Mountain Top Shop.
    pub shop_swappers_bought: u64,
    /// Override ticket->honey weight (if None, uses EconomyData::ticket_honey_equiv).
    pub ticket_honey_equiv_override: Option<f64>,
}

impl Default for PlayerBudget {
    fn default() -> Self {
        Self {
            free_swappers: 0,
            shop_swappers_bought: 0,
            ticket_honey_equiv_override: None,
        }
    }
}

#[derive(Debug)]
pub enum DataError {
    Io(std::io::Error),
    Json(serde_json::Error),
    Validation(String),
}

impl fmt::Display for DataError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "io error: {e}"),
            Self::Json(e) => write!(f, "json error: {e}"),
            Self::Validation(msg) => write!(f, "validation error: {msg}"),
        }
    }
}

impl std::error::Error for DataError {}

impl From<std::io::Error> for DataError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

impl From<serde_json::Error> for DataError {
    fn from(e: serde_json::Error) -> Self {
        Self::Json(e)
    }
}

impl EconomyData {
    pub fn load(path: impl AsRef<Path>) -> Result<Self, DataError> {
        let raw = fs::read_to_string(path)?;
        Self::from_json_str(&raw)
    }

    pub fn from_json_str(raw: &str) -> Result<Self, DataError> {
        let data: Self = serde_json::from_str(raw)?;
        data.validate()?;
        Ok(data)
    }

    pub fn validate(&self) -> Result<(), DataError> {
        if self.schema_version != 1 {
            return Err(DataError::Validation(format!(
                "unsupported economy schema_version {}",
                self.schema_version
            )));
        }
        let sum = self.rarity_odds.sum();
        if (sum - 1.0).abs() > 1e-6 {
            return Err(DataError::Validation(format!(
                "rarity_odds must sum to 1.0, got {sum}"
            )));
        }
        if !(0.0 < self.gifted_chance && self.gifted_chance <= 1.0) {
            return Err(DataError::Validation("invalid gifted_chance".into()));
        }
        if self.swapper_shop.max_ticket_cost < self.swapper_shop.initial_ticket_cost {
            return Err(DataError::Validation(
                "swapper max_ticket_cost < initial_ticket_cost".into(),
            ));
        }
        Ok(())
    }

    /// Number of bees sharing the given rarity in the Royal Jelly pool.
    pub fn pool_count(rarity: Rarity) -> usize {
        BeeId::ALL.iter().filter(|b| b.rarity() == rarity).count()
    }

    /// Per-jelly probability of rolling `bee` (optionally gifted).
    /// Returns `None` for Common and Event bees (cannot be rolled via Royal Jelly).
    pub fn roll_prob(&self, bee: BeeId, require_gifted: bool) -> Option<f64> {
        let tier_prob = match bee.rarity() {
            Rarity::Rare => self.rarity_odds.rare,
            Rarity::Epic => self.rarity_odds.epic,
            Rarity::Legendary => self.rarity_odds.legendary,
            Rarity::Mythic => self.rarity_odds.mythic,
            Rarity::Common | Rarity::Event => return None,
        };
        let count = Self::pool_count(bee.rarity()) as f64;
        let mut p = tier_prob / count;
        if require_gifted {
            p *= self.gifted_chance;
        }
        Some(p)
    }

    /// Expected number of Royal Jellies to roll `bee` (geometric distribution mean 1/p).
    /// Returns `None` if the bee cannot be obtained via Royal Jelly.
    pub fn expected_rj(&self, bee: BeeId, require_gifted: bool) -> Option<f64> {
        self.roll_prob(bee, require_gifted).map(|p| 1.0 / p)
    }

    /// Expected honey cost (at shop RJ price) to roll `bee`.
    pub fn expected_roll_honey(&self, bee: BeeId, require_gifted: bool) -> Option<f64> {
        self.expected_rj(bee, require_gifted)
            .map(|rj| rj * self.rj_honey_cost)
    }

    /// Ticket cost for using `swappers_used` total swaps under `budget`.
    pub fn swappers_ticket_cost(&self, swappers_used: u64, budget: PlayerBudget) -> u64 {
        let to_buy = swappers_used.saturating_sub(budget.free_swappers);
        self.swapper_shop
            .total_tickets(budget.shop_swappers_bought, to_buy)
    }

    /// Honey-equivalent cost of using `swappers_used` swaps under `budget`.
    pub fn swappers_honey_equiv(&self, swappers_used: u64, budget: PlayerBudget) -> f64 {
        let tickets = self.swappers_ticket_cost(swappers_used, budget) as f64;
        let weight = budget
            .ticket_honey_equiv_override
            .unwrap_or(self.ticket_honey_equiv);
        tickets * weight
    }
}