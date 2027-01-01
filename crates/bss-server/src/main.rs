use std::env;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use axum::extract::State;
use axum::http::{StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use bss_core::{
    Action, AdviceRequest, BSS_STAGGER, BeeId, ComboCatalog, DesiredBee, EconomyData, Hive,
    HiveMask, PlayerBudget, RemoveBee, SolveRequest, advise_combo, decode_hive, decode_plan,
    encode_hive, parse_slot, simulate_plan, solve,
};
use include_dir::{Dir, include_dir};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tower_http::cors::{Any, CorsLayer};

static WEB_DIST: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/../../web/dist");
static DEFAULT_ECONOMY: &str = include_str!("../../../data/economy.json");
static DEFAULT_COMBOS: &str = include_str!("../../../data/combos.json");

struct AppState {
    economy: EconomyData,
    catalog: ComboCatalog,
}

fn load_economy(data_dir: &PathBuf) -> EconomyData {
    let path = data_dir.join("economy.json");
    if path.exists() {
        println!("using external {}", path.display());
        EconomyData::load(&path).expect("failed to load external economy.json")
    } else {
        EconomyData::from_json_str(DEFAULT_ECONOMY).expect("invalid embedded economy.json")
    }
}

fn load_combos(data_dir: &PathBuf) -> ComboCatalog {
    let path = data_dir.join("combos.json");
    if path.exists() {
        println!("using external {}", path.display());
        ComboCatalog::load(&path).expect("failed to load external combos.json")
    } else {
        ComboCatalog::from_json_str(DEFAULT_COMBOS).expect("invalid embedded combos.json")
    }
}

fn open_browser(url: &str) {
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("cmd")
        .args(["/C", "start", "", url])
        .spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(url).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = std::process::Command::new("xdg-open").arg(url).spawn();
}

async fn serve_embedded(uri: Uri) -> Response {
    let raw_path = uri.path().trim_start_matches('/');
    let rel_path = if raw_path.is_empty() {
        "index.html"
    } else {
        raw_path
    };

    let file = WEB_DIST
        .get_file(rel_path)
        .or_else(|| WEB_DIST.get_file("index.html"));

    let Some(file) = file else {
        return (StatusCode::NOT_FOUND, "not found").into_response();
    };

    let mime = mime_guess::from_path(file.path()).first_or_octet_stream();
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, mime.as_ref().to_string())],
        file.contents(),
    )
        .into_response()
}

#[tokio::main]
async fn main() {
    let no_open = env::args().any(|a| a == "--no-open");
    let data_dir = env::var("BSS_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("data"));
    let port: u16 = env::var("BSS_PORT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(8787);

    let economy = load_economy(&data_dir);
    let catalog = load_combos(&data_dir);
    let state = Arc::new(AppState { economy, catalog });

    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);

    let app = Router::new()
        .route("/api/health", get(health))
        .route("/api/meta", get(get_meta))
        .route("/api/scan", post(post_scan))
        .route("/api/advise", post(post_advise))
        .route("/api/solve", post(post_solve))
        .route("/api/verify", post(post_verify))
        .fallback(serve_embedded)
        .layer(cors)
        .with_state(state);

    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let url = format!("http://{addr}");
    println!("buttybuilder v{} listening on {url}", env!("CARGO_PKG_VERSION"));
    println!("Close this window (or press Ctrl+C) to stop.");

    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("failed to bind TCP listener (is port 8787 already in use?)");

    if !no_open {
        open_browser(&url);
    }

    axum::serve(listener, app).await.expect("server error");
}

async fn health() -> impl IntoResponse {
    Json(json!({ "ok": true, "service": "buttybuilder", "version": env!("CARGO_PKG_VERSION") }))
}

fn bad_request(msg: impl Into<String>) -> Response {
    (
        StatusCode::BAD_REQUEST,
        Json(json!({ "ok": false, "error": msg.into() })),
    )
        .into_response()
}

fn parse_slots_mask(slots: &[String]) -> Result<HiveMask, String> {
    let mut mask = HiveMask::EMPTY;
    for s in slots {
        let trimmed = s.trim();
        if trimmed.is_empty() {
            continue;
        }
        let slot = parse_slot(trimmed).map_err(|e| e.to_string())?;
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

fn fmt_elapsed(ns: u64) -> String {
    if ns >= 1_000_000_000 {
        format!("{:.2}s", ns as f64 / 1e9)
    } else if ns >= 1_000_000 {
        format!("{:.2}ms", ns as f64 / 1e6)
    } else if ns >= 1_000 {
        format!("{:.1}µs", ns as f64 / 1e3)
    } else {
        format!("{ns}ns")
    }
}

fn default_true() -> bool {
    true
}

fn active_matches_json(catalog: &ComboCatalog, hive: &Hive) -> Vec<serde_json::Value> {
    catalog
        .find_active_disjoint(hive, BSS_STAGGER)
        .into_iter()
        .map(|(combo, _, slots)| {
            json!({
                "id": combo.id,
                "name": combo.name,
                "bonus": combo.bonus,
                "slots": slots.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
            })
        })
        .collect()
}

async fn get_meta(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let bees: Vec<_> = BeeId::ALL
        .iter()
        .map(|&bee| {
            json!({
                "code": bee.code(),
                "name": bee.name(),
                "rarity": format!("{:?}", bee.rarity()),
                "color": format!("{:?}", bee.color()),
                "expected_rj": state.economy.expected_rj(bee, false),
                "expected_rj_gifted": state.economy.expected_rj(bee, true),
            })
        })
        .collect();

    let combos: Vec<_> = state
        .catalog
        .combos
        .iter()
        .map(|c| {
            json!({
                "id": c.id,
                "name": c.name,
                "tags": c.tags,
                "bonus": c.bonus,
                "reward": c.reward,
                "cells": c.cells.iter().map(|cell| json!({
                    "q": cell.offset.q,
                    "r": cell.offset.r,
                    "bee": cell.bee.code(),
                    "gifted": cell.gifted,
                    "mutation": cell.mutation.map(|m| m.code()),
                })).collect::<Vec<_>>(),
            })
        })
        .collect();

    Json(json!({
        "ok": true,
        "stagger": "OddUp",
        "economy": state.economy,
        "bees": bees,
        "combos": combos,
        "combos_checked_date": state.catalog.checked_date,
    }))
}

#[derive(Deserialize)]
struct ScanRequest {
    hive_dsl: String,
}

async fn post_scan(
    State(state): State<Arc<AppState>>,
    Json(req): Json<ScanRequest>,
) -> Response {
    let hive = match decode_hive(&req.hive_dsl) {
        Ok(h) => h,
        Err(e) => return bad_request(e.to_string()),
    };
    let matches = active_matches_json(&state.catalog, &hive);
    Json(json!({ "ok": true, "matches": matches })).into_response()
}

#[derive(Deserialize)]
struct AdviseApiRequest {
    hive_dsl: String,
    combo_id: String,
    #[serde(default)]
    locked_slots: Vec<String>,
    #[serde(default = "default_true")]
    preserve_existing_combos: bool,
    #[serde(default)]
    limit: Option<usize>,
}

async fn post_advise(
    State(state): State<Arc<AppState>>,
    Json(req): Json<AdviseApiRequest>,
) -> Response {
    let hive = match decode_hive(&req.hive_dsl) {
        Ok(h) => h,
        Err(e) => return bad_request(e.to_string()),
    };
    let Some(combo) = state.catalog.by_id(&req.combo_id) else {
        return bad_request(format!("unknown combo id '{}'", req.combo_id));
    };
    let locked = match parse_slots_mask(&req.locked_slots) {
        Ok(m) => m,
        Err(e) => return bad_request(e),
    };

    let mut reserved = HiveMask::EMPTY;
    if req.preserve_existing_combos {
        for (active, mask, _) in state.catalog.find_active_disjoint(&hive, BSS_STAGGER) {
            if active.id != combo.id {
                reserved |= mask;
            }
        }
    }

    let options = advise_combo(&AdviceRequest {
        hive: &hive,
        combo,
        locked_slots: locked,
        reserved_slots: reserved,
        stagger: BSS_STAGGER,
        limit: req.limit.unwrap_or(12).clamp(1, 30),
    });

    let items: Vec<_> = options
        .into_iter()
        .map(|opt| {
            json!({
                "slots": opt.slots.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
                "score": opt.score,
                "verdict": opt.verdict.code(),
                "exact_matches": opt.exact_matches,
                "mutate_only": opt.mutate_only,
                "cells_to_change": opt.cells_to_change,
                "swappable_count": opt.swappable_count,
                "lost_bees": opt.lost_bees.iter().map(|lb| json!({
                    "slot": lb.slot.to_string(),
                    "bee": lb.bee.code(),
                    "gifted": lb.gifted,
                    "mutation": lb.mutation.map(|m| m.code()),
                    "level": lb.level,
                    "target_bee": lb.target_bee.code(),
                    "target_gifted": lb.target_gifted,
                    "total_in_hive": lb.total_in_hive,
                    "gifted_in_hive": lb.gifted_in_hive,
                    "is_event": lb.is_event,
                    "is_unique_gifted": lb.is_unique_gifted,
                    "is_unique_species": lb.is_unique_species,
                    "is_duplicate": lb.is_duplicate,
                    "can_swap_from_hive": lb.can_swap_from_hive,
                })).collect::<Vec<_>>(),
            })
        })
        .collect();

    Json(json!({
        "ok": true,
        "combo_id": combo.id,
        "combo_name": combo.name,
        "combo_bonus": combo.bonus,
        "options": items,
    }))
    .into_response()
}

#[derive(Deserialize)]
struct DesiredBeeDto {
    bee: String,
    #[serde(default)]
    gifted: bool,
    min_count: u8,
}

#[derive(Deserialize)]
struct RemoveBeeDto {
    bee: String,
    count: u8,
}

#[derive(Deserialize)]
struct SolveApiRequest {
    hive_dsl: String,
    #[serde(default)]
    combo_ids: Vec<String>,
    #[serde(default)]
    desired_bees: Vec<DesiredBeeDto>,
    #[serde(default)]
    remove_bees: Vec<RemoveBeeDto>,
    #[serde(default)]
    locked_slots: Vec<String>,
    #[serde(default)]
    replaceable_slots: Vec<String>,
    #[serde(default)]
    must_remove_slots: Vec<String>,
    #[serde(default)]
    replace_all_unlocked: bool,
    #[serde(default = "default_true")]
    preserve_existing_combos: bool,
    #[serde(default)]
    free_swappers: u64,
    #[serde(default)]
    shop_swappers_bought: u64,
    #[serde(default)]
    ticket_honey_equiv: Option<f64>,
    #[serde(default)]
    max_nodes: Option<u64>,
    #[serde(default)]
    time_limit_ms: Option<u64>,
}

#[derive(Serialize)]
struct ActionDto {
    dsl: String,
    kind: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    a: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    b: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    slot: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    target: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    gifted: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    expected_rj: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    mutation: Option<String>,
}

fn action_to_dto(act: &Action) -> ActionDto {
    match *act {
        Action::Swap { a, b } => ActionDto {
            dsl: act.encode(),
            kind: "swap",
            a: Some(a.to_string()),
            b: Some(b.to_string()),
            slot: None,
            target: None,
            gifted: None,
            expected_rj: None,
            mutation: None,
        },
        Action::Roll {
            slot,
            target,
            gifted,
            expected_rj,
        } => ActionDto {
            dsl: act.encode(),
            kind: "roll",
            a: None,
            b: None,
            slot: Some(slot.to_string()),
            target: Some(target.code().to_string()),
            gifted: Some(gifted),
            expected_rj,
            mutation: None,
        },
        Action::Mutate { slot, mutation } => ActionDto {
            dsl: act.encode(),
            kind: "mutate",
            a: None,
            b: None,
            slot: Some(slot.to_string()),
            target: None,
            gifted: None,
            expected_rj: None,
            mutation: Some(mutation.code().to_string()),
        },
        Action::Lock { slot } => ActionDto {
            dsl: act.encode(),
            kind: "lock",
            a: None,
            b: None,
            slot: Some(slot.to_string()),
            target: None,
            gifted: None,
            expected_rj: None,
            mutation: None,
        },
    }
}

async fn post_solve(
    State(state): State<Arc<AppState>>,
    Json(req): Json<SolveApiRequest>,
) -> Response {
    let hive = match decode_hive(&req.hive_dsl) {
        Ok(h) => h,
        Err(e) => return bad_request(e.to_string()),
    };
    let user_locked = match parse_slots_mask(&req.locked_slots) {
        Ok(m) => m,
        Err(e) => return bad_request(e),
    };
    let must_remove = match parse_slots_mask(&req.must_remove_slots) {
        Ok(m) => m & !user_locked & hive.occupied_mask(),
        Err(e) => return bad_request(e),
    };

    let mut desired_bees = Vec::with_capacity(req.desired_bees.len());
    for dto in req.desired_bees {
        let Some(bee) = BeeId::from_code(dto.bee.trim()) else {
            return bad_request(format!("unknown bee code '{}'", dto.bee));
        };
        desired_bees.push(DesiredBee::new(bee, dto.gifted, dto.min_count));
    }

    let mut remove_bees = Vec::with_capacity(req.remove_bees.len());
    for dto in req.remove_bees {
        let Some(bee) = BeeId::from_code(dto.bee.trim()) else {
            return bad_request(format!("unknown bee code '{}'", dto.bee));
        };
        remove_bees.push(RemoveBee::new(bee, dto.count));
    }

    let budget = PlayerBudget {
        free_swappers: req.free_swappers,
        shop_swappers_bought: req.shop_swappers_bought,
        ticket_honey_equiv_override: req.ticket_honey_equiv,
    };

    let combo_ids = req.combo_ids;
    let replace_all_unlocked = req.replace_all_unlocked;
    let replaceable_slots_raw = req.replaceable_slots;
    let preserve_existing_combos = req.preserve_existing_combos;
    let max_nodes = req.max_nodes;
    let time_limit_ms = req.time_limit_ms.or(Some(5_000));
    let state_bg = Arc::clone(&state);

    let result = tokio::task::spawn_blocking(move || {
        let mut locked = user_locked;
        let mut reserved = HiveMask::EMPTY;

        if preserve_existing_combos {
            for (combo, mask, _) in state_bg.catalog.find_active_disjoint(&hive, BSS_STAGGER) {
                if mask.intersects(must_remove) {
                    continue;
                }
                if combo_ids.contains(&combo.id) {
                    locked |= mask;
                } else {
                    reserved |= mask;
                }
            }
        }

        let hard_locked = locked | reserved;
        let replaceable = if replace_all_unlocked {
            hive.occupied_mask() & !hard_locked
        } else {
            parse_slots_mask(&replaceable_slots_raw)? & !hard_locked
        };

        let mut targets = Vec::with_capacity(combo_ids.len());
        for id in &combo_ids {
            let def = state_bg
                .catalog
                .by_id(id)
                .ok_or_else(|| format!("unknown combo id '{id}'"))?;
            targets.push(def);
        }

        let sol = solve(&SolveRequest {
            hive: &hive,
            target_combos: targets,
            desired_bees,
            locked_slots: locked,
            reserved_slots: reserved,
            replaceable_slots: replaceable,
            must_remove_slots: must_remove,
            remove_bees,
            budget,
            economy: &state_bg.economy,
            stagger: BSS_STAGGER,
            max_nodes,
            time_limit_ms,
        })
        .map_err(|e| e.to_string())?;

        let after = simulate_plan(&hive, &sol.actions, hard_locked, sol.effective_replaceable)
            .map_err(|e| format!("verification failed: {e}"))?;

        let mut dsl_lines = Vec::with_capacity(sol.actions.len() + sol.placements.len() + 5);
        dsl_lines.push(format!(
            "OK swaps={} tickets={} rj={:.0} honey={} total={} mut={} nodes={} time={} partial={}",
            sol.cost.swaps_used,
            sol.cost.swapper_tickets,
            sol.cost.expected_rj.round(),
            fmt_honey(sol.cost.expected_rj_honey),
            fmt_honey(sol.cost.total_honey_equiv),
            sol.cost.mutations_needed,
            sol.nodes_explored,
            fmt_elapsed(sol.elapsed_ns),
            sol.timed_out
        ));
        for p in &sol.placements {
            let slots = p
                .slots
                .iter()
                .map(|s| s.to_string())
                .collect::<Vec<_>>()
                .join(",");
            dsl_lines.push(format!("P {} {}", p.combo_id, slots));
        }
        if !sol.removed_by_type.is_empty() {
            let rm = sol
                .removed_by_type
                .iter()
                .map(|r| format!("{}({}{})", r.slot, r.bee.code(), if r.gifted { "*" } else { "" }))
                .collect::<Vec<_>>()
                .join(",");
            dsl_lines.push(format!("DEL {rm}"));
        }
        for act in &sol.actions {
            dsl_lines.push(act.encode());
        }
        if !sol.remaining_removals.is_empty() {
            let rem = sol
                .remaining_removals
                .iter()
                .map(|s| s.to_string())
                .collect::<Vec<_>>()
                .join(",");
            dsl_lines.push(format!("REM {rem}"));
        }
        let after_dsl = encode_hive(&after);
        dsl_lines.push(format!("AFTER {after_dsl}"));

        let initial_matches = active_matches_json(&state_bg.catalog, &hive);
        let mut step_hives = Vec::with_capacity(sol.actions.len());
        let mut step_matches = Vec::with_capacity(sol.actions.len());
        for i in 1..=sol.actions.len() {
            let snap =
                simulate_plan(&hive, &sol.actions[..i], hard_locked, sol.effective_replaceable)
                    .map_err(|e| e.to_string())?;
            step_matches.push(active_matches_json(&state_bg.catalog, &snap));
            step_hives.push(encode_hive(&snap));
        }

        let final_matches = active_matches_json(&state_bg.catalog, &after);

        Ok::<_, String>(json!({
            "ok": true,
            "verified": true,
            "timed_out": sol.timed_out,
            "elapsed_ns": sol.elapsed_ns,
            "elapsed_label": fmt_elapsed(sol.elapsed_ns),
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
            "removed_by_type": sol.removed_by_type.iter().map(|r| json!({
                "slot": r.slot.to_string(),
                "bee": r.bee.code(),
                "gifted": r.gifted,
                "mutation": r.mutation.map(|m| m.code()),
            })).collect::<Vec<_>>(),
            "mutations_needed_list": sol.mutations_needed_list.iter().map(|mt| json!({
                "slot": mt.slot.to_string(),
                "bee": mt.bee.code(),
                "mutation": mt.mutation.code(),
                "mutation_name": mt.mutation.name(),
            })).collect::<Vec<_>>(),
            "initial_matches": initial_matches,
            "step_matches": step_matches,
            "final_matches": final_matches,
            "actions": sol.actions.iter().map(action_to_dto).collect::<Vec<_>>(),
            "remaining_removals": sol.remaining_removals.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
            "step_hives": step_hives,
            "after_hive": after_dsl,
            "dsl": dsl_lines.join("\n"),
        }))
    })
    .await;

    match result {
        Ok(Ok(payload)) => Json(payload).into_response(),
        Ok(Err(msg)) => bad_request(msg),
        Err(join_err) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "ok": false, "error": join_err.to_string() })),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
struct VerifyApiRequest {
    hive_dsl: String,
    plan_dsl: String,
    #[serde(default)]
    locked_slots: Vec<String>,
    #[serde(default)]
    replaceable_slots: Vec<String>,
    #[serde(default)]
    must_remove_slots: Vec<String>,
    #[serde(default)]
    replace_all_unlocked: bool,
}

async fn post_verify(
    State(state): State<Arc<AppState>>,
    Json(req): Json<VerifyApiRequest>,
) -> Response {
    let hive = match decode_hive(&req.hive_dsl) {
        Ok(h) => h,
        Err(e) => return bad_request(e.to_string()),
    };
    let actions = match decode_plan(&req.plan_dsl) {
        Ok(a) => a,
        Err(e) => return bad_request(e.to_string()),
    };
    let locked = match parse_slots_mask(&req.locked_slots) {
        Ok(m) => m,
        Err(e) => return bad_request(e),
    };
    let must_remove = match parse_slots_mask(&req.must_remove_slots) {
        Ok(m) => m & !locked & hive.occupied_mask(),
        Err(e) => return bad_request(e),
    };
    let replaceable = if req.replace_all_unlocked {
        hive.occupied_mask() & !locked
    } else {
        match parse_slots_mask(&req.replaceable_slots) {
            Ok(m) => m & !locked,
            Err(e) => return bad_request(e),
        }
    };
    let effective_replaceable = (replaceable | must_remove) & !locked;

    let after = match simulate_plan(&hive, &actions, locked, effective_replaceable) {
        Ok(h) => h,
        Err(e) => return bad_request(e),
    };
    let matches = active_matches_json(&state.catalog, &after);

    Json(json!({
        "ok": true,
        "verified": true,
        "steps": actions.len(),
        "after_hive": encode_hive(&after),
        "matches": matches,
    }))
    .into_response()
}