use core::fmt;

use crate::bee::{BeeId, BeeSlot, Hive, Mutation};
use crate::hex::{HIVE_COLS, HIVE_ROWS, Slot};

const HIVE_PREFIX: &str = "H1:";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DslError {
    MissingPrefix,
    WrongRowCount { expected: usize, got: usize },
    WrongColCount { row: u8, expected: usize, got: usize },
    UnknownBeeCode(String),
    UnknownMutationCode(String),
    InvalidLevel(String),
    InvalidSlot(String),
    InvalidAction(String),
}

impl fmt::Display for DslError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingPrefix => write!(f, "expected hive string starting with '{HIVE_PREFIX}'"),
            Self::WrongRowCount { expected, got } => {
                write!(f, "expected {expected} rows, got {got}")
            }
            Self::WrongColCount { row, expected, got } => {
                write!(f, "row {row}: expected {expected} cols, got {got}")
            }
            Self::UnknownBeeCode(s) => write!(f, "unknown bee code '{s}'"),
            Self::UnknownMutationCode(s) => write!(f, "unknown mutation code '{s}'"),
            Self::InvalidLevel(s) => write!(f, "invalid level '{s}'"),
            Self::InvalidSlot(s) => write!(f, "invalid slot '{s}'"),
            Self::InvalidAction(s) => write!(f, "invalid action '{s}'"),
        }
    }
}

impl std::error::Error for DslError {}

pub fn encode_slot_token(entry: Option<BeeSlot>) -> String {
    let Some(bs) = entry else {
        return ".".to_string();
    };
    let mut s = String::with_capacity(10);
    s.push_str(bs.bee.code());
    if bs.gifted {
        s.push('*');
    }
    if let Some(m) = bs.mutation {
        s.push('#');
        s.push_str(m.code());
    }
    if let Some(lvl) = bs.level {
        s.push('@');
        s.push_str(&lvl.to_string());
    }
    s
}

pub fn decode_slot_token(token: &str) -> Result<Option<BeeSlot>, DslError> {
    let tok = token.trim();
    if tok == "." || tok.is_empty() {
        return Ok(None);
    }

    let (before_lvl, level) = match tok.split_once('@') {
        Some((left, lvl_str)) => {
            let lvl: u8 = lvl_str
                .parse()
                .map_err(|_| DslError::InvalidLevel(lvl_str.to_string()))?;
            (left, Some(lvl))
        }
        None => (tok, None),
    };

    let (before_mut, mutation) = match before_lvl.split_once('#') {
        Some((left, mut_str)) => {
            let m = Mutation::from_code(mut_str)
                .ok_or_else(|| DslError::UnknownMutationCode(mut_str.to_string()))?;
            (left, Some(m))
        }
        None => (before_lvl, None),
    };

    let (code, gifted) = match before_mut.strip_suffix('*') {
        Some(c) => (c, true),
        None => (before_mut, false),
    };

    let bee = BeeId::from_code(code).ok_or_else(|| DslError::UnknownBeeCode(code.to_string()))?;

    Ok(Some(BeeSlot {
        bee,
        gifted,
        mutation,
        level,
    }))
}

/// Encode a 5x10 hive into compact token-efficient DSL:
/// `H1:<row10>/<row9>/.../<row1>`, where each row is 5 comma-separated tokens.
pub fn encode_hive(hive: &Hive) -> String {
    let mut out = String::with_capacity(220);
    out.push_str(HIVE_PREFIX);
    for row in (0..HIVE_ROWS).rev() {
        if row != HIVE_ROWS - 1 {
            out.push('/');
        }
        for col in 0..HIVE_COLS {
            if col != 0 {
                out.push(',');
            }
            let slot = Slot::from_col_row(col, row).expect("in bounds");
            out.push_str(&encode_slot_token(hive.get(slot)));
        }
    }
    out
}

pub fn decode_hive(input: &str) -> Result<Hive, DslError> {
    let body = input
        .trim()
        .strip_prefix(HIVE_PREFIX)
        .ok_or(DslError::MissingPrefix)?;
    let rows: Vec<&str> = body.split('/').collect();
    if rows.len() != HIVE_ROWS as usize {
        return Err(DslError::WrongRowCount {
            expected: HIVE_ROWS as usize,
            got: rows.len(),
        });
    }

    let mut hive = Hive::empty();
    for (idx, row_str) in rows.iter().enumerate() {
        let row = HIVE_ROWS - 1 - (idx as u8);
        let cols: Vec<&str> = row_str.split(',').collect();
        if cols.len() != HIVE_COLS as usize {
            return Err(DslError::WrongColCount {
                row: row + 1,
                expected: HIVE_COLS as usize,
                got: cols.len(),
            });
        }
        for (col_idx, tok) in cols.iter().enumerate() {
            let slot = Slot::from_col_row(col_idx as u8, row).expect("in bounds");
            hive.set(slot, decode_slot_token(tok)?);
        }
    }
    Ok(hive)
}

/// Parse 1-based slot coordinate like `c3r6` (col 1..=5, row 1..=10).
pub fn parse_slot(s: &str) -> Result<Slot, DslError> {
    let s = s.trim();
    let rest = s
        .strip_prefix('c')
        .ok_or_else(|| DslError::InvalidSlot(s.to_string()))?;
    let (c_str, r_str) = rest
        .split_once('r')
        .ok_or_else(|| DslError::InvalidSlot(s.to_string()))?;
    let c: u8 = c_str
        .parse()
        .map_err(|_| DslError::InvalidSlot(s.to_string()))?;
    let r: u8 = r_str
        .parse()
        .map_err(|_| DslError::InvalidSlot(s.to_string()))?;
    if c == 0 || r == 0 {
        return Err(DslError::InvalidSlot(s.to_string()));
    }
    Slot::from_col_row(c - 1, r - 1).ok_or_else(|| DslError::InvalidSlot(s.to_string()))
}

/// Atomic player step in a hive transition plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Swap {
        a: Slot,
        b: Slot,
    },
    Roll {
        slot: Slot,
        target: BeeId,
        gifted: bool,
        expected_rj: Option<u64>,
    },
    Mutate {
        slot: Slot,
        mutation: Mutation,
    },
    Lock {
        slot: Slot,
    },
}

impl Action {
    pub fn encode(&self) -> String {
        match self {
            Self::Swap { a, b } => format!("SW {a} {b}"),
            Self::Roll {
                slot,
                target,
                gifted,
                expected_rj,
            } => {
                let star = if *gifted { "*" } else { "" };
                match expected_rj {
                    Some(e) => format!("RJ {slot}->{target}{star} e={e}"),
                    None => format!("RJ {slot}->{target}{star}"),
                }
            }
            Self::Mutate { slot, mutation } => format!("MT {slot}#{}", mutation.code()),
            Self::Lock { slot } => format!("LK {slot}"),
        }
    }

    pub fn decode(line: &str) -> Result<Self, DslError> {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.is_empty() {
            return Err(DslError::InvalidAction(line.to_string()));
        }
        match parts[0] {
            "SW" if parts.len() == 3 => Ok(Self::Swap {
                a: parse_slot(parts[1])?,
                b: parse_slot(parts[2])?,
            }),
            "RJ" if parts.len() == 2 || parts.len() == 3 => {
                let (slot_s, target_s) = parts[1]
                    .split_once("->")
                    .ok_or_else(|| DslError::InvalidAction(line.to_string()))?;
                let slot = parse_slot(slot_s)?;
                let (code, gifted) = match target_s.strip_suffix('*') {
                    Some(c) => (c, true),
                    None => (target_s, false),
                };
                let target = BeeId::from_code(code)
                    .ok_or_else(|| DslError::UnknownBeeCode(code.to_string()))?;
                let expected_rj = if parts.len() == 3 {
                    let e_str = parts[2]
                        .strip_prefix("e=")
                        .ok_or_else(|| DslError::InvalidAction(line.to_string()))?;
                    Some(
                        e_str
                            .parse::<u64>()
                            .map_err(|_| DslError::InvalidAction(line.to_string()))?,
                    )
                } else {
                    None
                };
                Ok(Self::Roll {
                    slot,
                    target,
                    gifted,
                    expected_rj,
                })
            }
            "MT" if parts.len() == 2 => {
                let (slot_s, mut_s) = parts[1]
                    .split_once('#')
                    .ok_or_else(|| DslError::InvalidAction(line.to_string()))?;
                let slot = parse_slot(slot_s)?;
                let mutation = Mutation::from_code(mut_s)
                    .ok_or_else(|| DslError::UnknownMutationCode(mut_s.to_string()))?;
                Ok(Self::Mutate { slot, mutation })
            }
            "LK" if parts.len() == 2 => Ok(Self::Lock {
                slot: parse_slot(parts[1])?,
            }),
            _ => Err(DslError::InvalidAction(line.to_string())),
        }
    }
}

pub fn encode_plan(actions: &[Action]) -> String {
    actions
        .iter()
        .map(Action::encode)
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn decode_plan(text: &str) -> Result<Vec<Action>, DslError> {
    let mut out = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("//") {
            continue;
        }
        out.push(Action::decode(trimmed)?);
    }
    Ok(out)
}