use std::env;
use std::fs;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::process;

use bss_core::{
    Action, BSS_STAGGER, BeeId, ComboCatalog, EconomyData, HiveMask, PlayerBudget, SolveRequest,
    decode_hive, decode_plan, encode_hive, parse_slot, simulate_plan, solve,
};
use serde_json::json;

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if let Err(err) = run(&args) {
        eprintln!("ERR {err}");
        process::exit(1);
    }
}

fn run(args: &[String]) -> Result<(), String> {
    let Some(cmd) = args.first().map(String::as_str) else {
        print_usage();
        return Ok(());
    };
    let rest = &args[1..];
    match cmd {
        "bees" => cmd_bees(rest),
        "combos" => cmd_combos(rest),
        "scan" => cmd_scan(rest),
        "solve" => cmd_solve(rest),
        "verify" => cmd_verify(rest),
        "stdio" => cmd_stdio(rest),
        "-h" | "--help" | "help" => {
            print_usage();
            Ok(())
        }
        other => Err(format!("unknown command '{other}' (run with --help)")),
    }
}

fn print_usage() {
    println!(
        "\
buttybuilder CLI (bss-cli)
Usage:
  bss-cli bees [--data DIR]
  bss-cli combos [--data DIR]
  bss-cli scan --hive <H1:...> [--data DIR] [--format dsl|human|json]
  bss-cli solve --hive <H1:...> --combos <id1,id2> [options]
  bss-cli verify --hive <H1:...> (--plan <DSL> | --plan-file <PATH>) [options]
  bss-cli stdio [--data DIR]

Solve/verify options:
  --data <DIR>            Directory with economy.json & combos.json (default: data)
  --lock <c1r1,c2r2>      Locked slots (never moved, never rolled)
  --replace <c1r1,c2r2>   Slots allowed to be destroyed/rolled via RJ
  --replace-all           Allow rolling any occupied non-locked slot
  --free-swappers <N>     Free Slot-Swappers in inventory (default: 0)
  --shop-bought <N>       Swappers already bought from shop (default: 0)
  --ticket-equiv <HONEY>  Override honey equivalent of 1 ticket
  --max-nodes <N>         Safety cap on explored layouts
  --format <MODE>         Output format: dsl (default), human, json"
    );
}

fn flag_value<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    let mut i = 0;
    while i < args.len() {
        if args[i] == name {
            return args.get(i + 1).map(String::as_str);
        }
        i += 1;
    }
    None
}

fn has_flag(args: &[String], name: &str) -> bool {
    args.iter().any(|a| a == name)
}

fn data_dir(args: &[String]) -> PathBuf {
    PathBuf::from(flag_value(args, "--data").unwrap_or("data"))
}

fn load_data(dir: &Path) -> Result<(EconomyData, ComboCatalog), String> {
    let econ = EconomyData::load(dir.join("economy.json"))
        .map_err(|e| format!("failed to load economy.json: {e}"))?;
    let catalog = ComboCatalog::load(dir.join("combos.json"))
        .map_err(|e| format!("failed to load combos.json: {e}"))?;
    Ok((econ, catalog))
}

fn parse_slot_mask(raw: Option<&str>) -> Result<HiveMask, String> {
    let Some(s) = raw else {
        return Ok(HiveMask::EMPTY);
    };
    let mut mask = HiveMask::EMPTY;
    for part in s.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let slot = parse_slot(part).map_err(|e| e.to_string())?;
        mask |= HiveMask::from_slot(slot);
    }
    Ok(mask)
}

fn fmt_honey(value: f64) -> String {
    let abs = value.abs();
    if abs >= 1e12 {
        format!("{:.2}T", value / 1e12)
    } else if abs >= 1e9 {
        format!("{:.2}B", value / 1e9)
    } else if abs >= 1e6 {
        format!("{:.2}M", value / 1e6)
    } else if abs >= 1e3 {
        format!("{:.1}K", value / 1e3)
    } else {
        format!("{value:.0}")
    }
}

fn cmd_bees(args: &[String]) -> Result<(), String> {
    let dir = data_dir(args);
    let econ = EconomyData::load(dir.join("economy.json"))
        .map_err(|e| format!("failed to load economy.json: {e}"))?;
    println!(
        "{:<4} {:<16} {:<10} {:<10} {:>10} {:>12}",
        "CODE", "NAME", "RARITY", "COLOR", "E[RJ]", "E[RJ*]"
    );
    for &bee in BeeId::ALL {
        let rj = econ
            .expected_rj(bee, false)
            .map(|v| format!("{v:.1}"))
            .unwrap_or_else(|| "-".into());
        let rj_g = econ
            .expected_rj(bee, true)
            .map(|v| format!("{v:.0}"))
            .unwrap_or_else(|| "-".into());
        println!(
            "{:<4} {:<16} {:<10?} {:<10?} {:>10} {:>12}",
            bee.code(),
            bee.name(),
            bee.rarity(),
            bee.color(),
            rj,
            rj_g
        );
    }
    Ok(())
}

fn cmd_combos(args: &[String]) -> Result<(), String> {
    let dir = data_dir(args);
    let catalog = ComboCatalog::load(dir.join("combos.json"))
        .map_err(|e| format!("failed to load combos.json: {e}"))?;
    for c in &catalog.combos {
        let cells = c
            .cells
            .iter()
            .map(|cell| {
                let star = if cell.gifted { "*" } else { "" };
                format!("{}{star}@({},{})", cell.bee.code(), cell.offset.q, cell.offset.r)
            })
            .collect::<Vec<_>>()
            .join(" ");
        if c.bonus.is_empty() {
            println!("{} | {} | {}", c.id, c.name, cells);
        } else {
            println!("{} | {} | {} | {}", c.id, c.name, cells, c.bonus);
        }
    }
    Ok(())
}

fn cmd_scan(args: &[String]) -> Result<(), String> {
    let dir = data_dir(args);
    let (_, catalog) = load_data(&dir)?;
    let hive_str = flag_value(args, "--hive").ok_or("missing --hive <H1:...>")?;
    let hive = decode_hive(hive_str).map_err(|e| e.to_string())?;
    let format = flag_value(args, "--format").unwrap_or("dsl");
    let found = catalog.find_matches(&hive, BSS_STAGGER);

    match format {
        "dsl" => {
            println!("SCAN matches={}", found.len());
            for (combo, mask) in found {
                let slots = mask
                    .iter()
                    .map(|s| s.to_string())
                    .collect::<Vec<_>>()
                    .join(",");
                println!("M {} {}", combo.id, slots);
            }
        }
        "human" => {
            if found.is_empty() {
                println!("No catalog combos currently active.");
            } else {
                println!("Active combos ({}):", found.len());
                for (combo, mask) in found {
                    let slots = mask
                        .iter()
                        .map(|s| s.to_string())
                        .collect::<Vec<_>>()
                        .join(", ");
                    println!("  - {} ({}): [{}]", combo.name, combo.id, slots);
                }
            }
        }
        "json" => {
            let items: Vec<_> = found
                .into_iter()
                .map(|(combo, mask)| {
                    json!({
                        "id": combo.id,
                        "name": combo.name,
                        "slots": mask.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
                    })
                })
                .collect();
            println!(
                "{}",
                serde_json::to_string_pretty(&json!({ "matches": items }))
                    .map_err(|e| e.to_string())?
            );
        }
        other => return Err(format!("unknown --format '{other}'")),
    }
    Ok(())
}

fn cmd_solve(args: &[String]) -> Result<(), String> {
    let dir = data_dir(args);
    let (econ, catalog) = load_data(&dir)?;
    let hive_str = flag_value(args, "--hive").ok_or("missing --hive <H1:...>")?;
    let combos_str = flag_value(args, "--combos").ok_or("missing --combos <id1,id2>")?;
    let format = flag_value(args, "--format").unwrap_or("dsl");

    let hive = decode_hive(hive_str).map_err(|e| e.to_string())?;
    let locked = parse_slot_mask(flag_value(args, "--lock"))?;
    let replaceable = if has_flag(args, "--replace-all") {
        hive.occupied_mask() & !locked
    } else {
        parse_slot_mask(flag_value(args, "--replace"))? & !locked
    };

    let mut targets = Vec::new();
    for id in combos_str.split(',').map(str::trim).filter(|s| !s.is_empty()) {
        let def = catalog
            .by_id(id)
            .ok_or_else(|| format!("unknown combo id '{id}'"))?;
        targets.push(def);
    }

    let free_swappers: u64 = flag_value(args, "--free-swappers")
        .map(|s| s.parse().map_err(|_| format!("invalid --free-swappers '{s}'")))
        .transpose()?
        .unwrap_or(0);
    let shop_swappers_bought: u64 = flag_value(args, "--shop-bought")
        .map(|s| s.parse().map_err(|_| format!("invalid --shop-bought '{s}'")))
        .transpose()?
        .unwrap_or(0);
    let ticket_honey_equiv_override: Option<f64> = flag_value(args, "--ticket-equiv")
        .map(|s| s.parse().map_err(|_| format!("invalid --ticket-equiv '{s}'")))
        .transpose()?;
    let max_nodes: Option<u64> = flag_value(args, "--max-nodes")
        .map(|s| s.parse().map_err(|_| format!("invalid --max-nodes '{s}'")))
        .transpose()?;

    let budget = PlayerBudget {
        free_swappers,
        shop_swappers_bought,
        ticket_honey_equiv_override,
    };

    let sol = solve(&SolveRequest {
        hive: &hive,
        target_combos: targets.clone(),
        locked_slots: locked,
        replaceable_slots: replaceable,
        budget,
        economy: &econ,
        stagger: BSS_STAGGER,
        max_nodes,
        desired_bees: vec![],
        must_remove_slots: HiveMask::EMPTY,
    })
    .map_err(|e| e.to_string())?;

    // Mandatory safety verification before outputting any plan.
    let after = simulate_plan(&hive, &sol.actions, locked, replaceable)
        .map_err(|e| format!("INTERNAL VERIFY FAILED: {e}"))?;
    for p in &sol.placements {
        let def = catalog.by_id(&p.combo_id).unwrap();
        if !def.matches_at(&after, &p.slots) {
            return Err(format!(
                "INTERNAL VERIFY FAILED: combo '{}' not satisfied after simulation",
                p.combo_id
            ));
        }
    }

    let after_dsl = encode_hive(&after);
    match format {
        "dsl" => {
            println!(
                "OK swaps={} tickets={} rj={:.0} honey={} total={} mut={} nodes={}",
                sol.cost.swaps_used,
                sol.cost.swapper_tickets,
                sol.cost.expected_rj.round(),
                fmt_honey(sol.cost.expected_rj_honey),
                fmt_honey(sol.cost.total_honey_equiv),
                sol.cost.mutations_needed,
                sol.nodes_explored
            );
            for p in &sol.placements {
                let slots = p
                    .slots
                    .iter()
                    .map(|s| s.to_string())
                    .collect::<Vec<_>>()
                    .join(",");
                println!("P {} {}", p.combo_id, slots);
            }
            for act in &sol.actions {
                println!("{}", act.encode());
            }
            println!("AFTER {after_dsl}");
        }
        "human" => {
            println!("=== Optimal Plan (VERIFIED) ===");
            println!(
                "Swappers: {} ({} tickets) | Expected RJ: {:.0} ({}) | Total equiv: {} | Nodes: {}",
                sol.cost.swaps_used,
                sol.cost.swapper_tickets,
                sol.cost.expected_rj.round(),
                fmt_honey(sol.cost.expected_rj_honey),
                fmt_honey(sol.cost.total_honey_equiv),
                sol.nodes_explored
            );
            if sol.cost.mutations_needed > 0 {
                println!("Mutations required: {}", sol.cost.mutations_needed);
            }
            println!("\nPlaced combos:");
            for p in &sol.placements {
                let slots = p
                    .slots
                    .iter()
                    .map(|s| s.to_string())
                    .collect::<Vec<_>>()
                    .join(", ");
                println!("  - {} ({}): [{}]", p.combo_name, p.combo_id, slots);
            }
            println!("\nSteps ({}):", sol.actions.len());
            if sol.actions.is_empty() {
                println!("  (already satisfied — 0 actions needed!)");
            } else {
                for (i, act) in sol.actions.iter().enumerate() {
                    println!("  {:>2}. {}", i + 1, describe_action(act));
                }
            }
            println!("\nAfter: {after_dsl}");
        }
        "json" => {
            let obj = json!({
                "ok": true,
                "verified": true,
                "cost": {
                    "swaps_used": sol.cost.swaps_used,
                    "swapper_tickets": sol.cost.swapper_tickets,
                    "expected_rj": sol.cost.expected_rj,
                    "expected_rj_honey": sol.cost.expected_rj_honey,
                    "total_honey_equiv": sol.cost.total_honey_equiv,
                    "mutations_needed": sol.cost.mutations_needed,
                },
                "nodes_explored": sol.nodes_explored,
                "placements": sol.placements.iter().map(|p| json!({
                    "id": p.combo_id,
                    "name": p.combo_name,
                    "slots": p.slots.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
                })).collect::<Vec<_>>(),
                "actions": sol.actions.iter().map(Action::encode).collect::<Vec<_>>(),
                "after_hive": after_dsl,
            });
            println!(
                "{}",
                serde_json::to_string_pretty(&obj).map_err(|e| e.to_string())?
            );
        }
        other => return Err(format!("unknown --format '{other}'")),
    }
    Ok(())
}

fn describe_action(act: &Action) -> String {
    match *act {
        Action::Swap { a, b } => format!("Slot-Swapper: {a} <-> {b}"),
        Action::Roll {
            slot,
            target,
            gifted,
            expected_rj,
        } => {
            let g = if gifted { "Gifted " } else { "" };
            let e = expected_rj
                .map(|v| format!(" (~{v} RJ)"))
                .unwrap_or_default();
            format!("Royal Jelly: {slot} -> {g}{}{e}", target.name())
        }
        Action::Mutate { slot, mutation } => format!("Mutate: {slot} -> #{}", mutation.code()),
        Action::Lock { slot } => format!("Lock: {slot}"),
    }
}

fn cmd_verify(args: &[String]) -> Result<(), String> {
    let dir = data_dir(args);
    let (_, catalog) = load_data(&dir)?;
    let hive_str = flag_value(args, "--hive").ok_or("missing --hive <H1:...>")?;
    let plan_text = if let Some(inline) = flag_value(args, "--plan") {
        inline.replace(';', "\n")
    } else if let Some(path) = flag_value(args, "--plan-file") {
        fs::read_to_string(path).map_err(|e| format!("failed to read plan file: {e}"))?
    } else {
        return Err("missing --plan <DSL> or --plan-file <PATH>".into());
    };

    let hive = decode_hive(hive_str).map_err(|e| e.to_string())?;
    let actions = decode_plan(&plan_text).map_err(|e| e.to_string())?;
    let locked = parse_slot_mask(flag_value(args, "--lock"))?;
    let replaceable = if has_flag(args, "--replace-all") {
        hive.occupied_mask() & !locked
    } else {
        parse_slot_mask(flag_value(args, "--replace"))? & !locked
    };

    let after = simulate_plan(&hive, &actions, locked, replaceable)?;
    let matched = catalog.find_matches(&after, BSS_STAGGER);

    println!("OK verified steps={}", actions.len());
    println!("AFTER {}", encode_hive(&after));
    for (combo, mask) in matched {
        let slots = mask
            .iter()
            .map(|s| s.to_string())
            .collect::<Vec<_>>()
            .join(",");
        println!("M {} {}", combo.id, slots);
    }
    Ok(())
}

fn cmd_stdio(args: &[String]) -> Result<(), String> {
    let dir = data_dir(args);
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    writeln!(stdout, "READY buttybuilder/0.1").map_err(|e| e.to_string())?;
    stdout.flush().map_err(|e| e.to_string())?;

    for line in stdin.lock().lines() {
        let line = line.map_err(|e| e.to_string())?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.eq_ignore_ascii_case("quit") || trimmed.eq_ignore_ascii_case("exit") {
            break;
        }
        let mut tokens: Vec<String> = trimmed.split_whitespace().map(str::to_string).collect();
        if !tokens.iter().any(|t| t == "--data") {
            tokens.push("--data".into());
            tokens.push(dir.to_string_lossy().into_owned());
        }
        if let Err(err) = run(&tokens) {
            println!("ERR {err}");
        }
        println!("END");
        stdout.flush().map_err(|e| e.to_string())?;
    }
    Ok(())
}