<script lang="ts">
  import { onDestroy, onMount } from 'svelte';
  import {
    HIVE_COLS,
    HIVE_ROWS,
    decodeHive,
    encodeHive,
    parseSlotKey,
    sampleBlueHiveDsl,
    slotKey
  } from './lib/dsl';
  import type {
    AdviceVerdict,
    AdviseResponse,
    BeeMeta,
    BeeSlot,
    ComboAdviceOptionDto,
    ComboMeta,
    DesiredBeeInput,
    MetaResponse,
    PlacedCombo,
    PriorityMode,
    Rarity,
    RemoveBeeInput,
    SavedBuild,
    ScanResponse,
    SolveResponse
  } from './lib/types';

  const STORAGE_AUTOSAVE = 'buttybuilder_autosave_v2';
  const STORAGE_SAVES = 'buttybuilder_saves_v2';

  const HEX_R = 34;
  const HEX_INNER = 31.8;
  const HEX_CLIP = 29.8;
  const DY = Math.sqrt(3) * HEX_R;
  const PAD_X = 24;
  const PAD_Y = 22;
  const SVG_W = PAD_X * 2 + (HIVE_COLS - 1) * (1.5 * HEX_R) + 2 * HEX_R;
  const SVG_H = PAD_Y * 2 + (HIVE_ROWS + 0.5) * DY;

  const COMBO_COLORS = ['#3cf2ff', '#ffad3b', '#ff5da2', '#75ff66', '#c794ff', '#ffe954'];

  const EDGE_NEIGHBORS: [number, number][] = [
    [1, -1],
    [0, -1],
    [-1, 0],
    [-1, 1],
    [0, 1],
    [1, 0]
  ];

  const RARITY_RANK: Record<Rarity, number> = {
    Event: 0,
    Mythic: 1,
    Legendary: 2,
    Epic: 3,
    Rare: 4,
    Common: 5
  };

  const RARITY_COLOR: Record<Rarity, string> = {
    Common: '#9b8d7a',
    Rare: '#8fa4c2',
    Epic: '#e2b94e',
    Legendary: '#4fd0e5',
    Mythic: '#b686ff',
    Event: '#57d48e'
  };

  const RARITY_FILL: Record<Rarity, string> = {
    Common: '#3d342a',
    Rare: '#283241',
    Epic: '#453819',
    Legendary: '#183d47',
    Mythic: '#342254',
    Event: '#1c402c'
  };

  const BEE_COLOR_RU: Record<BeeMeta['color'], string> = {
    Blue: 'Синяя',
    Red: 'Красная',
    Colorless: 'Белая'
  };

  const BEE_COLOR_HEX: Record<BeeMeta['color'], string> = {
    Blue: '#4dabf7',
    Red: '#ff6b6b',
    Colorless: '#e9ecef'
  };

  const VERDICT_LABEL: Record<AdviceVerdict, string> = {
    active: 'Уже активен',
    ideal: 'Только мутации',
    safe: 'Безопасно (дубли)',
    moderate: 'Средне',
    risky: 'Опасно (уник. ★)',
    critical: 'Критично (Event)'
  };

  const MUTATIONS = [
    { code: '', label: 'Без мутации', color: '#ffffff' },
    { code: 'b', label: 'Ability Rate', color: '#b8a5ed' },
    { code: 'a', label: 'Attack', color: '#e83a36' },
    { code: 'c', label: 'Convert Rate', color: '#feca41' },
    { code: 'cc', label: 'Critical Chance', color: '#47cf72' },
    { code: 'e', label: 'Energy', color: '#ac8c58' },
    { code: 'g', label: 'Gather Amount', color: '#ceff80' },
    { code: 'ic', label: 'Instant Conv', color: '#f3fe1e' },
    { code: 'ms', label: 'Movespeed', color: '#4fb8f0' }
  ];
  const MUT_MAP = new Map(MUTATIONS.map((m) => [m.code, m]));

  const PRIORITY_TICKET_HONEY: Record<PriorityMode, number> = {
    save_swappers: 1e12,
    balanced: 1e9,
    save_honey: 2e7
  };

  type HiveColorFilter = 'All' | 'Blue' | 'Red' | 'Colorless';
  type ComboFilter = 'all' | 'selected' | 'plain' | 'gifted' | 'mutation';

  interface HexCellView {
    key: string;
    col: number;
    row: number;
    cx: number;
    cy: number;
    outerPts: string;
    innerPts: string;
    clipPts: string;
    bs: BeeSlot | null;
    fill: string;
    img: string | null;
    mutColor: string;
    mutLabel: string;
    isLocked: boolean;
    isRep: boolean;
    isMustRm: boolean;
    adviceColor: string | null;
    comboTint: string | null;
    comboName: string | null;
    comboBonus: string | null;
    isRollTarget: boolean;
    isMutTarget: boolean;
    labelText: string;
  }

  interface OutlineSegment {
    x1: number;
    y1: number;
    x2: number;
    y2: number;
    color: string;
  }

  interface MiniHexItem {
    cx: number;
    cy: number;
    pts: string;
    bee: string;
    gifted: boolean;
    img: string;
  }

  interface ComboView {
    meta: ComboMeta;
    miniCells: MiniHexItem[];
    viewBox: string;
    reqMut: string | null;
    reqMutColor: string;
    reqMutLabel: string;
    hasGifted: boolean;
    searchText: string;
  }

  interface SwapAnimView {
    pathAB: string;
    pathBA: string;
    midX: number;
    midY: number;
    imgA: string | null;
    imgB: string | null;
    fillA: string;
    fillB: string;
    giftedA: boolean;
    giftedB: boolean;
    codeA: string;
    codeB: string;
    ghostsA: { pts: string; o: number; delay: number }[];
    ghostsB: { pts: string; o: number; delay: number }[];
  }

  interface CompositionItem {
    code: string;
    name: string;
    total: number;
    gifted: number;
  }

  function makeEmptyGrid(): (BeeSlot | null)[][] {
    return Array.from({ length: HIVE_ROWS }, () =>
      Array.from({ length: HIVE_COLS }, () => null)
    );
  }

  function clampInt(val: number, min: number, max: number): number {
    if (!Number.isFinite(val)) return min;
    return Math.max(min, Math.min(max, Math.round(val)));
  }

  function truncate(s: string, maxLen: number): string {
    return s.length > maxLen ? `${s.slice(0, maxLen - 1)}…` : s;
  }

  function countGridBees(g: (BeeSlot | null)[][]): { total: number; gifted: number } {
    let total = 0;
    let gifted = 0;
    for (let r = 0; r < HIVE_ROWS; r++) {
      for (let c = 0; c < HIVE_COLS; c++) {
        const bs = g[r][c];
        if (!bs) continue;
        total++;
        if (bs.gifted) gifted++;
      }
    }
    return { total, gifted };
  }

  function quadPt(
    x0: number,
    y0: number,
    cx: number,
    cy: number,
    x1: number,
    y1: number,
    t: number
  ): { x: number; y: number } {
    const inv = 1 - t;
    return {
      x: inv * inv * x0 + 2 * inv * t * cx + t * t * x1,
      y: inv * inv * y0 + 2 * inv * t * cy + t * t * y1
    };
  }

  let meta = $state<MetaResponse | null>(null);
  let beeMap = $derived(new Map((meta?.bees ?? []).map((b) => [b.code, b])));

  let grid = $state<(BeeSlot | null)[][]>(makeEmptyGrid());
  let hiveDslInput = $state(encodeHive(makeEmptyGrid()));

  let locked = $state<Set<string>>(new Set());
  let replaceable = $state<Set<string>>(new Set());
  let mustRemove = $state<Set<string>>(new Set());

  let tab = $state<'bees' | 'goals' | 'advisor' | 'plan' | 'saves'>('bees');
  let tool = $state<'paint' | 'lock' | 'replace' | 'remove'>('paint');

  let brushBee = $state('BY');
  let brushGifted = $state(false);
  let brushMutation = $state('');
  let brushLevel = $state(16);
  let beeSearch = $state('');
  let colorFilter = $state<HiveColorFilter>('All');

  let showDesiredPicker = $state(false);
  let desiredSearch = $state('');
  let desiredGifted = $state(false);
  let desiredCount = $state(1);
  let desiredBees = $state<DesiredBeeInput[]>([]);

  let showRemovePicker = $state(false);
  let removeSearch = $state('');
  let removeCount = $state(1);
  let removeBees = $state<RemoveBeeInput[]>([]);

  let showRjPicker = $state(false);
  let rjSearch = $state('');
  let rjCount = $state(1);

  let comboSearch = $state('');
  let comboFilter = $state<ComboFilter>('all');
  let selectedCombos = $state<Set<string>>(new Set());

  let availableSwappers = $state(0);
  let priorityMode = $state<PriorityMode>('balanced');
  let preserveExisting = $state(true);

  // Advisor state
  let advisorSearch = $state('');
  let advisorComboId = $state('');
  let advisorLoading = $state(false);
  let advisorResult = $state<AdviseResponse | null>(null);
  let previewAdviceIdx = $state<number | null>(null);

  let solving = $state(false);
  let errorMsg = $state('');
  let statusMsg = $state('');
  let comboToast = $state('');
  let comboToastTimer: number | null = null;

  let solveResult = $state<SolveResponse | null>(null);
  let liveCombos = $state<PlacedCombo[]>([]);
  let stepIndex = $state(-1);
  let animNonce = $state(0);
  let playing = $state(false);
  let playTimer: number | null = null;
  let brokenIcons = $state<Set<string>>(new Set());

  let savedBuilds = $state<SavedBuild[]>([]);
  let saveName = $state('');
  let showDslBox = $state(false);
  let fileInputEl = $state<HTMLInputElement | null>(null);
  let hydrated = $state(false);
  let scanTimer: number | null = null;
  let lastComboKeys = new Set<string>();

  let dragButton = $state<0 | 2 | null>(null);
  let dragMarkAdd = $state(true);
  let lastDraggedKey = '';

  let hoveredKey = $state<string | null>(null);
  let tipX = $state(0);
  let tipY = $state(0);

  function hexCenter(col: number, row: number): { cx: number; cy: number } {
    const cx = PAD_X + col * (1.5 * HEX_R) + HEX_R;
    const cy = PAD_Y + (HIVE_ROWS - 1 - row) * DY + (col % 2 === 1 ? 0 : DY / 2) + DY / 2;
    return { cx, cy };
  }

  function hexVertex(cx: number, cy: number, r: number, i: number): [number, number] {
    const a = (Math.PI / 180) * (60 * (i % 6));
    return [cx + r * Math.cos(a), cy + r * Math.sin(a)];
  }

  function hexPoints(cx: number, cy: number, r: number): string {
    const pts: string[] = [];
    for (let i = 0; i < 6; i++) {
      const [x, y] = hexVertex(cx, cy, r, i);
      pts.push(`${x.toFixed(1)},${y.toFixed(1)}`);
    }
    return pts.join(' ');
  }

  function iconUrl(bee: string, gifted: boolean): string | null {
    const gKey = `${bee}_gifted`;
    if (gifted && !brokenIcons.has(gKey)) return `/bees/${gKey}.png`;
    if (!brokenIcons.has(bee)) return `/bees/${bee}.png`;
    return null;
  }

  function markIconBroken(bee: string, gifted: boolean) {
    const key = gifted && !brokenIcons.has(`${bee}_gifted`) ? `${bee}_gifted` : bee;
    if (brokenIcons.has(key)) return;
    const next = new Set(brokenIcons);
    next.add(key);
    brokenIcons = next;
  }

  function mutColor(code: string | null | undefined): string {
    if (!code) return '#ffffff';
    return MUT_MAP.get(code)?.color ?? '#6ef2ff';
  }

  function mutLabel(code: string | null | undefined): string {
    if (!code) return '';
    return MUT_MAP.get(code)?.label ?? code;
  }

  function slotFill(bs: BeeSlot | null): string {
    if (!bs) return '#1a1e28';
    const info = beeMap.get(bs.bee);
    return info ? RARITY_FILL[info.rarity] : '#262b38';
  }

  function shortBeeName(code: string): string {
    const info = beeMap.get(code);
    if (!info) return code;
    return info.name.replace(/ Bee$/, '');
  }

  function stopAutoPlay() {
    playing = false;
    if (playTimer) {
      window.clearInterval(playTimer);
      playTimer = null;
    }
  }

  function goToStep(next: number) {
    if (!solveResult) return;
    stepIndex = Math.max(-1, Math.min(solveResult.actions.length - 1, next));
    animNonce++;
  }

  function toggleAutoPlay() {
    if (!solveResult || solveResult.actions.length === 0) return;
    if (playing) {
      stopAutoPlay();
      return;
    }
    if (stepIndex >= solveResult.actions.length - 1) goToStep(-1);
    playing = true;
    playTimer = window.setInterval(() => {
      if (!solveResult || stepIndex >= solveResult.actions.length - 1) {
        stopAutoPlay();
        return;
      }
      goToStep(stepIndex + 1);
    }, 680);
  }

  let isPlaybackStep = $derived(solveResult !== null && stepIndex >= 0);

  let activeGrid = $derived.by(() => {
    if (!solveResult || stepIndex < 0) return grid;
    const snap = solveResult.step_hives[stepIndex];
    return snap ? decodeHive(snap) : grid;
  });

  let prevGrid = $derived.by(() => {
    if (!solveResult || stepIndex <= 0) return grid;
    const snap = solveResult.step_hives[stepIndex - 1];
    return snap ? decodeHive(snap) : grid;
  });

  let activeAction = $derived(
    solveResult && stepIndex >= 0 ? solveResult.actions[stepIndex] ?? null : null
  );

  let displayedCombos = $derived.by((): PlacedCombo[] => {
    if (!solveResult) return liveCombos;
    if (stepIndex < 0) return solveResult.initial_matches ?? liveCombos;
    if (solveResult.step_matches && solveResult.step_matches[stepIndex]) {
      return solveResult.step_matches[stepIndex];
    }
    return solveResult.final_matches ?? [];
  });

  let hiveStats = $derived.by(() => {
    let total = 0;
    let gifted = 0;
    let mutated = 0;
    const types = new Set<string>();
    const giftedTypes = new Set<string>();
    for (let r = 0; r < HIVE_ROWS; r++) {
      for (let c = 0; c < HIVE_COLS; c++) {
        const bs = activeGrid[r][c];
        if (!bs) continue;
        total++;
        types.add(bs.bee);
        if (bs.gifted) {
          gifted++;
          giftedTypes.add(bs.bee);
        }
        if (bs.mutation) mutated++;
      }
    }
    return { total, gifted, giftedTypes: giftedTypes.size, types: types.size, mutated };
  });

  let hiveComposition = $derived.by((): CompositionItem[] => {
    const map = new Map<string, { total: number; gifted: number }>();
    for (let r = 0; r < HIVE_ROWS; r++) {
      for (let c = 0; c < HIVE_COLS; c++) {
        const bs = activeGrid[r][c];
        if (!bs) continue;
        const cur = map.get(bs.bee) ?? { total: 0, gifted: 0 };
        cur.total++;
        if (bs.gifted) cur.gifted++;
        map.set(bs.bee, cur);
      }
    }
    return Array.from(map.entries())
      .map(([code, v]) => ({ code, name: shortBeeName(code), total: v.total, gifted: v.gifted }))
      .sort((a, b) => b.total - a.total || b.gifted - a.gifted || a.name.localeCompare(b.name));
  });

  let ownedCountByBee = $derived.by(() => {
    const map = new Map<string, { total: number; gifted: number }>();
    for (let r = 0; r < HIVE_ROWS; r++) {
      for (let c = 0; c < HIVE_COLS; c++) {
        const bs = grid[r][c];
        if (!bs) continue;
        const cur = map.get(bs.bee) ?? { total: 0, gifted: 0 };
        cur.total++;
        if (bs.gifted) cur.gifted++;
        map.set(bs.bee, cur);
      }
    }
    return map;
  });

  // Preview colors on hive when hovering/selecting an option in the Advisor tab
  let adviceHighlightBySlot = $derived.by(() => {
    const map = new Map<string, string>();
    if (tab !== 'advisor' || !advisorResult || previewAdviceIdx === null) return map;
    const opt = advisorResult.options[previewAdviceIdx];
    if (!opt) return map;
    const lostBySlot = new Map(opt.lost_bees.map((lb) => [lb.slot, lb]));
    for (const s of opt.slots) {
      const lb = lostBySlot.get(s);
      if (!lb) {
        map.set(s, '#38d98b'); // already matching / mutate-only
      } else if (lb.is_event || lb.is_unique_gifted) {
        map.set(s, '#ff5263'); // critical / unique gifted warning
      } else if (lb.is_unique_species) {
        map.set(s, '#ff9838'); // unique species
      } else {
        map.set(s, '#ffcf40'); // safe duplicate
      }
    }
    return map;
  });

  let comboMetaBySlot = $derived.by(() => {
    const map = new Map<string, { color: string; name: string; bonus: string }>();
    displayedCombos.forEach((p, idx) => {
      const color = COMBO_COLORS[idx % COMBO_COLORS.length];
      for (const s of p.slots) {
        map.set(s, { color, name: p.name, bonus: p.bonus ?? '' });
      }
    });
    return map;
  });

  let hexCells = $derived.by((): HexCellView[] => {
    const out: HexCellView[] = [];
    for (let i = 0; i < HIVE_ROWS; i++) {
      const row = HIVE_ROWS - 1 - i;
      for (let col = 0; col < HIVE_COLS; col++) {
        const key = slotKey(col, row);
        const { cx, cy } = hexCenter(col, row);
        const bs = activeGrid[row][col];
        const cm = comboMetaBySlot.get(key);
        out.push({
          key,
          col,
          row,
          cx,
          cy,
          outerPts: hexPoints(cx, cy, HEX_R - 0.6),
          innerPts: hexPoints(cx, cy, HEX_INNER),
          clipPts: hexPoints(cx, cy, HEX_CLIP),
          bs,
          fill: slotFill(bs),
          img: bs ? iconUrl(bs.bee, bs.gifted) : null,
          mutColor: mutColor(bs?.mutation),
          mutLabel: mutLabel(bs?.mutation),
          isLocked: locked.has(key),
          isRep: !isPlaybackStep && replaceable.has(key),
          isMustRm: !isPlaybackStep && mustRemove.has(key),
          adviceColor: adviceHighlightBySlot.get(key) ?? null,
          comboTint: cm?.color ?? null,
          comboName: cm?.name ?? null,
          comboBonus: cm?.bonus ?? null,
          isRollTarget: activeAction?.kind === 'roll' && activeAction.slot === key,
          isMutTarget: activeAction?.kind === 'mutate' && activeAction.slot === key,
          labelText: bs ? `${bs.bee}${bs.gifted ? '*' : ''}` : ''
        });
      }
    }
    return out;
  });

  let hoveredCell = $derived(
    hoveredKey ? hexCells.find((c) => c.key === hoveredKey) ?? null : null
  );

  let hoveredBeeMeta = $derived(
    hoveredCell?.bs ? beeMap.get(hoveredCell.bs.bee) ?? null : null
  );

  let comboOutlines = $derived.by((): OutlineSegment[] => {
    const segs: OutlineSegment[] = [];
    displayedCombos.forEach((combo, idx) => {
      const color = COMBO_COLORS[idx % COMBO_COLORS.length];
      const members = new Set(combo.slots);
      for (const key of combo.slots) {
        const parsed = parseSlotKey(key);
        if (!parsed) continue;
        const { col, row } = parsed;
        const q = col;
        const r = row - Math.floor(col / 2);
        const { cx, cy } = hexCenter(col, row);
        for (let edge = 0; edge < 6; edge++) {
          const [dq, dr] = EDGE_NEIGHBORS[edge];
          const nq = q + dq;
          const nr = r + dr;
          const ncol = nq;
          const nrow = nr + Math.floor(nq / 2);
          const nKey =
            ncol >= 0 && ncol < HIVE_COLS && nrow >= 0 && nrow < HIVE_ROWS
              ? slotKey(ncol, nrow)
              : null;
          if (nKey && members.has(nKey)) continue;
          const [x1, y1] = hexVertex(cx, cy, HEX_R - 1.1, edge);
          const [x2, y2] = hexVertex(cx, cy, HEX_R - 1.1, edge + 1);
          segs.push({ x1, y1, x2, y2, color });
        }
      }
    });
    return segs;
  });

  let swapAnim = $derived.by((): SwapAnimView | null => {
    if (!activeAction || activeAction.kind !== 'swap' || !activeAction.a || !activeAction.b) {
      return null;
    }
    const pa = parseSlotKey(activeAction.a);
    const pb = parseSlotKey(activeAction.b);
    if (!pa || !pb) return null;
    const ca = hexCenter(pa.col, pa.row);
    const cb = hexCenter(pb.col, pb.row);
    const dx = cb.cx - ca.cx;
    const dy = cb.cy - ca.cy;
    const len = Math.hypot(dx, dy) || 1;
    const nx = -dy / len;
    const ny = dx / len;
    const bend = Math.min(40, Math.max(18, len * 0.24));

    const cpxA = (ca.cx + cb.cx) / 2 + nx * bend;
    const cpyA = (ca.cy + cb.cy) / 2 + ny * bend;
    const cpxB = (ca.cx + cb.cx) / 2 - nx * bend;
    const cpyB = (ca.cy + cb.cy) / 2 - ny * bend;

    const beeA = prevGrid[pa.row][pa.col];
    const beeB = prevGrid[pb.row][pb.col];
    const ts = [0.22, 0.42, 0.62, 0.8];

    return {
      pathAB: `M ${ca.cx.toFixed(1)} ${ca.cy.toFixed(1)} Q ${cpxA.toFixed(1)} ${cpyA.toFixed(1)} ${cb.cx.toFixed(1)} ${cb.cy.toFixed(1)}`,
      pathBA: `M ${cb.cx.toFixed(1)} ${cb.cy.toFixed(1)} Q ${cpxB.toFixed(1)} ${cpyB.toFixed(1)} ${ca.cx.toFixed(1)} ${ca.cy.toFixed(1)}`,
      midX: (ca.cx + cb.cx) / 2,
      midY: (ca.cy + cb.cy) / 2,
      imgA: beeA ? iconUrl(beeA.bee, beeA.gifted) : null,
      imgB: beeB ? iconUrl(beeB.bee, beeB.gifted) : null,
      fillA: slotFill(beeA),
      fillB: slotFill(beeB),
      giftedA: Boolean(beeA?.gifted),
      giftedB: Boolean(beeB?.gifted),
      codeA: beeA ? `${beeA.bee}${beeA.gifted ? '*' : ''}` : '',
      codeB: beeB ? `${beeB.bee}${beeB.gifted ? '*' : ''}` : '',
      ghostsA: ts.map((t, idx) => {
        const p = quadPt(ca.cx, ca.cy, cpxA, cpyA, cb.cx, cb.cy, t);
        return { pts: hexPoints(p.x, p.y, 13 + idx * 1.6), o: 0.14 + idx * 0.09, delay: idx * 35 };
      }),
      ghostsB: ts.map((t, idx) => {
        const p = quadPt(cb.cx, cb.cy, cpxB, cpyB, ca.cx, ca.cy, t);
        return { pts: hexPoints(p.x, p.y, 13 + idx * 1.6), o: 0.14 + idx * 0.09, delay: idx * 35 };
      })
    };
  });

  let filteredBees = $derived.by((): BeeMeta[] => {
    const q = beeSearch.trim().toLowerCase();
    return (meta?.bees ?? [])
      .filter((b) => {
        if (colorFilter !== 'All' && b.color !== colorFilter) return false;
        if (!q) return true;
        return b.name.toLowerCase().includes(q) || b.code.toLowerCase().includes(q);
      })
      .sort((a, b) => RARITY_RANK[a.rarity] - RARITY_RANK[b.rarity] || a.name.localeCompare(b.name));
  });

  let filteredDesiredBees = $derived.by((): BeeMeta[] => {
    const q = desiredSearch.trim().toLowerCase();
    return (meta?.bees ?? [])
      .filter((b) => !q || b.name.toLowerCase().includes(q) || b.code.toLowerCase().includes(q))
      .sort((a, b) => RARITY_RANK[a.rarity] - RARITY_RANK[b.rarity] || a.name.localeCompare(b.name));
  });

  let ownedList = $derived.by((): CompositionItem[] =>
    Array.from(ownedCountByBee.entries())
      .map(([code, v]) => ({ code, name: shortBeeName(code), total: v.total, gifted: v.gifted }))
      .sort((a, b) => b.total - a.total || a.name.localeCompare(b.name))
  );

  let filteredRemoveBees = $derived.by((): CompositionItem[] => {
    const q = removeSearch.trim().toLowerCase();
    return ownedList.filter(
      (item) => !q || item.name.toLowerCase().includes(q) || item.code.toLowerCase().includes(q)
    );
  });

  let filteredRjBees = $derived.by((): CompositionItem[] => {
    const q = rjSearch.trim().toLowerCase();
    return ownedList.filter(
      (item) => !q || item.name.toLowerCase().includes(q) || item.code.toLowerCase().includes(q)
    );
  });

  let comboViews = $derived.by((): ComboView[] => {
    const rMini = 10;
    return (meta?.combos ?? []).map((c) => {
      const raw = c.cells.map((cell) => {
        const cx = 1.5 * cell.q * rMini;
        const cy = -Math.sqrt(3) * (cell.r + cell.q / 2) * rMini;
        return { cx, cy, cell };
      });
      const minX = Math.min(...raw.map((p) => p.cx)) - rMini - 2;
      const maxX = Math.max(...raw.map((p) => p.cx)) + rMini + 2;
      const minY = Math.min(...raw.map((p) => p.cy)) - rMini - 2;
      const maxY = Math.max(...raw.map((p) => p.cy)) + rMini + 2;
      const miniCells: MiniHexItem[] = raw.map(({ cx, cy, cell }) => ({
        cx,
        cy,
        pts: hexPoints(cx, cy, rMini - 0.5),
        bee: cell.bee,
        gifted: cell.gifted,
        img: iconUrl(cell.bee, cell.gifted) ?? `/bees/${cell.bee}.png`
      }));
      const reqMut = c.cells.find((cell) => cell.mutation)?.mutation ?? null;
      const hasGifted = c.cells.some((cell) => cell.gifted);
      const beeNames = c.cells.map((cell) => `${cell.bee} ${shortBeeName(cell.bee)}`).join(' ');
      const mutInfo = reqMut ? MUT_MAP.get(reqMut) : undefined;
      return {
        meta: c,
        miniCells,
        viewBox: `${minX.toFixed(1)} ${minY.toFixed(1)} ${(maxX - minX).toFixed(1)} ${(maxY - minY).toFixed(1)}`,
        reqMut,
        reqMutColor: mutInfo?.color ?? '#6ef2ff',
        reqMutLabel: mutInfo?.label ?? (reqMut ?? ''),
        hasGifted,
        searchText: `${c.name} ${c.id} ${c.bonus} ${c.reward} ${beeNames} ${mutInfo?.label ?? ''}`.toLowerCase()
      };
    });
  });

  let filteredComboViews = $derived.by((): ComboView[] => {
    const q = comboSearch.trim().toLowerCase();
    return comboViews.filter((cv) => {
      if (comboFilter === 'selected' && !selectedCombos.has(cv.meta.id)) return false;
      if (comboFilter === 'plain' && (cv.hasGifted || cv.reqMut)) return false;
      if (comboFilter === 'gifted' && !cv.hasGifted) return false;
      if (comboFilter === 'mutation' && !cv.reqMut) return false;
      if (q && !cv.searchText.includes(q)) return false;
      return true;
    });
  });

  let filteredAdvisorCombos = $derived.by((): ComboView[] => {
    const q = advisorSearch.trim().toLowerCase();
    return comboViews.filter((cv) => !q || cv.searchText.includes(q)).slice(0, 18);
  });

  let tooltipStyle = $derived.by(() => {
    const w = 240;
    const h = 150;
    const x = Math.min(window.innerWidth - w - 12, tipX + 16);
    const y = Math.min(window.innerHeight - h - 12, Math.max(12, tipY + 14));
    return `left: ${x}px; top: ${y}px;`;
  });

  function snapshotCurrentState(name: string, useActive = false): SavedBuild {
    const src = useActive ? activeGrid : grid;
    const counts = countGridBees(src);
    return {
      id: `${Date.now()}-${Math.random().toString(36).slice(2, 7)}`,
      name: truncate(name.trim(), 36),
      updatedAt: new Date().toLocaleString('ru-RU'),
      beeCount: counts.total,
      giftedCount: counts.gifted,
      hiveDsl: encodeHive(src),
      locked: Array.from(locked),
      replaceable: Array.from(replaceable),
      mustRemove: Array.from(mustRemove),
      desiredBees: desiredBees.map((d) => ({ ...d })),
      removeBees: removeBees.map((r) => ({ ...r })),
      selectedCombos: Array.from(selectedCombos),
      availableSwappers,
      priorityMode,
      preserveExisting
    };
  }

  // Loads ONLY the hive (bees + levels + mutations + marks) by default so `Цели` NEVER get wiped!
  function applyBuild(b: SavedBuild, includeGoals: boolean) {
    const parsed = decodeHive(b.hiveDsl);
    grid = parsed.map((row) => row.map((cell) => (cell ? { ...cell } : null)));
    hiveDslInput = encodeHive(grid);
    locked = new Set(b.locked ?? []);
    replaceable = new Set(b.replaceable ?? []);
    mustRemove = new Set(b.mustRemove ?? []);
    if (includeGoals) {
      desiredBees = (b.desiredBees ?? []).map((d) => ({ ...d }));
      removeBees = (b.removeBees ?? []).map((r) => ({ ...r }));
      selectedCombos = new Set(b.selectedCombos ?? []);
      availableSwappers = clampInt(Number(b.availableSwappers) || 0, 0, 50);
      priorityMode = b.priorityMode ?? 'balanced';
      preserveExisting = b.preserveExisting ?? true;
    }
    advisorResult = null;
    previewAdviceIdx = null;
    resetPlayback();
    scheduleAutoScan(true);
  }

  function persistAutosave() {
    if (!hydrated) return;
    try {
      localStorage.setItem(STORAGE_AUTOSAVE, JSON.stringify(snapshotCurrentState('autosave', false)));
    } catch {
      // ignore
    }
  }

  function persistSaves() {
    try {
      localStorage.setItem(STORAGE_SAVES, JSON.stringify(savedBuilds));
    } catch {
      // ignore
    }
  }

  function saveNamedBuild() {
    const raw = saveName.trim();
    const clean =
      raw && !raw.startsWith('H1:') ? truncate(raw, 36) : `Улей #${savedBuilds.length + 1}`;
    const snap = snapshotCurrentState(clean, true);
    const existing = savedBuilds.findIndex((s) => s.name.toLowerCase() === clean.toLowerCase());
    if (existing !== -1) {
      const next = savedBuilds.slice();
      next[existing] = { ...snap, id: next[existing].id };
      savedBuilds = next;
    } else {
      savedBuilds = [snap, ...savedBuilds];
    }
    saveName = '';
    persistSaves();
    statusMsg = `Сохранён улей: ${clean}`;
  }

  function loadNamedBuild(b: SavedBuild, includeGoals: boolean) {
    errorMsg = '';
    try {
      applyBuild(b, includeGoals);
      persistAutosave();
      statusMsg = includeGoals
        ? `Загружены улей и цели: ${truncate(b.name, 28)}`
        : `Загружен улей (цели сохранены): ${truncate(b.name, 28)}`;
    } catch (e) {
      errorMsg = String(e);
    }
  }

  function deleteNamedBuild(id: string) {
    savedBuilds = savedBuilds.filter((s) => s.id !== id);
    persistSaves();
  }

  function exportJson() {
    const blob = new Blob([JSON.stringify(snapshotCurrentState('buttybuilder-hive', true), null, 2)], {
      type: 'application/json'
    });
    const url = URL.createObjectURL(blob);
    const a = document.createElement('a');
    a.href = url;
    a.download = 'buttybuilder-hive.json';
    a.click();
    URL.revokeObjectURL(url);
  }

  async function importJson(e: Event) {
    const input = e.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    if (!file) return;
    try {
      const text = await file.text();
      const parsed = JSON.parse(text) as SavedBuild;
      applyBuild(parsed, true);
      persistAutosave();
      statusMsg = `Импортировано: ${truncate(file.name, 28)}`;
    } catch (err) {
      errorMsg = `Ошибка импорта JSON: ${err}`;
    } finally {
      input.value = '';
    }
  }

  function applyPlanToHive() {
    if (!solveResult) return;
    try {
      grid = decodeHive(solveResult.after_hive);
      syncDslFromGrid();
      mustRemove = new Set();
      replaceable = new Set();
      removeBees = [];
      advisorResult = null;
      previewAdviceIdx = null;
      resetPlayback();
      persistAutosave();
      scheduleAutoScan(true);
      statusMsg = 'План применён в текущий улей.';
    } catch (e) {
      errorMsg = String(e);
    }
  }

  function syncDslFromGrid() {
    hiveDslInput = encodeHive(grid);
  }

  function resetPlayback() {
    stopAutoPlay();
    solveResult = null;
    stepIndex = -1;
  }

  function showComboCelebration(names: string[]) {
    comboToast = `Комбо собрано: ${names.join(', ')}!`;
    if (comboToastTimer) window.clearTimeout(comboToastTimer);
    comboToastTimer = window.setTimeout(() => {
      comboToast = '';
    }, 3800);
  }

  async function runLiveScan(silentInit = false) {
    try {
      const res = await fetch('/api/scan', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ hive_dsl: encodeHive(grid) })
      });
      const data: ScanResponse = await res.json();
      if (!data.ok) return;
      const newKeys = new Set(data.matches.map((m) => `${m.id}:${m.slots.join(',')}`));
      if (!silentInit) {
        const newlyFormed = data.matches
          .filter((m) => !lastComboKeys.has(`${m.id}:${m.slots.join(',')}`))
          .map((m) => m.name);
        if (newlyFormed.length > 0) showComboCelebration(newlyFormed);
      }
      lastComboKeys = newKeys;
      liveCombos = data.matches;
    } catch {
      // ignore transient errors
    }
  }

  function scheduleAutoScan(silentInit = false) {
    if (scanTimer) window.clearTimeout(scanTimer);
    scanTimer = window.setTimeout(() => {
      runLiveScan(silentInit);
    }, 90);
  }

  // Mark `count` bees of type `code` as green RJ directly on the hive (ungifted & lower lvl first!).
  function markRjByType(code: string) {
    const candidates: { key: string; tier: number; lvl: number }[] = [];
    for (let r = 0; r < HIVE_ROWS; r++) {
      for (let c = 0; c < HIVE_COLS; c++) {
        const bs = grid[r][c];
        const key = slotKey(c, r);
        if (!bs || bs.bee !== code || locked.has(key) || replaceable.has(key)) continue;
        const tier =
          !bs.gifted && !bs.mutation ? 0 : !bs.gifted ? 1 : !bs.mutation ? 2 : 3;
        candidates.push({ key, tier, lvl: bs.level ?? 0 });
      }
    }
    candidates.sort((a, b) => a.tier - b.tier || a.lvl - b.lvl);
    const take = candidates.slice(0, clampInt(rjCount, 1, 50));
    if (take.length === 0) {
      statusMsg = `Нет свободных пчёл типа ${shortBeeName(code)} для отметки RJ.`;
      return;
    }
    const next = new Set(replaceable);
    for (const c of take) next.add(c.key);
    replaceable = next;
    showRjPicker = false;
    rjSearch = '';
    resetPlayback();
    persistAutosave();
    statusMsg = `Отмечено RJ: ${take.map((t) => t.key).join(', ')}`;
  }

  async function runAdvise(comboId: string) {
    errorMsg = '';
    statusMsg = '';
    advisorComboId = comboId;
    advisorLoading = true;
    previewAdviceIdx = null;
    try {
      const res = await fetch('/api/advise', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          hive_dsl: encodeHive(grid),
          combo_id: comboId,
          locked_slots: Array.from(locked),
          preserve_existing_combos: preserveExisting,
          limit: 12
        })
      });
      const data: AdviseResponse = await res.json();
      if (!data.ok) {
        errorMsg = data.error ?? 'Не удалось подобрать варианты';
        return;
      }
      advisorResult = data;
      if (data.options.length > 0) previewAdviceIdx = 0;
    } catch (e) {
      errorMsg = String(e);
    } finally {
      advisorLoading = false;
    }
  }

  function applyAdviceOption(opt: ComboAdviceOptionDto, runNow: boolean) {
    if (!advisorResult) return;
    const nextRep = new Set(replaceable);
    for (const lb of opt.lost_bees) {
      if (!locked.has(lb.slot)) nextRep.add(lb.slot);
    }
    replaceable = nextRep;

    const nextCombos = new Set(selectedCombos);
    nextCombos.add(advisorResult.combo_id);
    selectedCombos = nextCombos;

    persistAutosave();
    if (runNow) {
      runSolve();
    } else {
      statusMsg = `Отмечены RJ (${opt.lost_bees.length}) и добавлено комбо ${advisorResult.combo_name}.`;
    }
  }

  function clearSlotMarks(key: string) {
    if (locked.has(key)) {
      const n = new Set(locked);
      n.delete(key);
      locked = n;
    }
    if (replaceable.has(key)) {
      const n = new Set(replaceable);
      n.delete(key);
      replaceable = n;
    }
    if (mustRemove.has(key)) {
      const n = new Set(mustRemove);
      n.delete(key);
      mustRemove = n;
    }
  }

  function applyHexAction(col: number, row: number, button: 0 | 2, shiftKey: boolean, isDrag: boolean) {
    const key = slotKey(col, row);
    if (isDrag && key === lastDraggedKey) return;
    lastDraggedKey = key;

    if (button === 2) {
      if (tool !== 'paint') {
        clearSlotMarks(key);
        resetPlayback();
        persistAutosave();
        return;
      }
      if (!grid[row][col]) return;
      const nextGrid = grid.map((r) => r.slice());
      nextGrid[row][col] = null;
      grid = nextGrid;
      clearSlotMarks(key);
      syncDslFromGrid();
      resetPlayback();
      persistAutosave();
      scheduleAutoScan(false);
      return;
    }

    if (tool === 'lock') {
      if (!isDrag) dragMarkAdd = !locked.has(key);
      const next = new Set(locked);
      if (dragMarkAdd) {
        next.add(key);
        const rep = new Set(replaceable);
        rep.delete(key);
        replaceable = rep;
        const rm = new Set(mustRemove);
        rm.delete(key);
        mustRemove = rm;
      } else {
        next.delete(key);
      }
      locked = next;
      resetPlayback();
      persistAutosave();
      return;
    }
    if (tool === 'replace') {
      if (locked.has(key)) return;
      if (!isDrag) dragMarkAdd = !replaceable.has(key);
      const next = new Set(replaceable);
      if (dragMarkAdd) next.add(key);
      else next.delete(key);
      replaceable = next;
      resetPlayback();
      persistAutosave();
      return;
    }
    if (tool === 'remove') {
      if (locked.has(key)) return;
      if (!isDrag) dragMarkAdd = !mustRemove.has(key);
      const next = new Set(mustRemove);
      if (dragMarkAdd) next.add(key);
      else next.delete(key);
      mustRemove = next;
      resetPlayback();
      persistAutosave();
      return;
    }

    const nextGrid = grid.map((r) => r.slice());
    if (shiftKey && nextGrid[row][col] && !isDrag) {
      const cur = nextGrid[row][col]!;
      nextGrid[row][col] = { ...cur, gifted: !cur.gifted };
    } else if (brushBee === '.') {
      nextGrid[row][col] = null;
      clearSlotMarks(key);
    } else {
      nextGrid[row][col] = {
        bee: brushBee,
        gifted: shiftKey ? true : brushGifted,
        mutation: brushMutation || null,
        level: clampInt(brushLevel, 1, 25)
      };
    }
    grid = nextGrid;
    syncDslFromGrid();
    resetPlayback();
    persistAutosave();
    scheduleAutoScan(false);
  }

  function onHexPointerDown(col: number, row: number, e: PointerEvent) {
    if (e.button !== 0 && e.button !== 2) return;
    e.preventDefault();
    dragButton = e.button;
    lastDraggedKey = '';
    applyHexAction(col, row, e.button, e.shiftKey, false);
  }

  function onHexPointerEnter(col: number, row: number, e: PointerEvent) {
    hoveredKey = slotKey(col, row);
    tipX = e.clientX;
    tipY = e.clientY;
    if (dragButton !== null) {
      applyHexAction(col, row, dragButton, e.shiftKey, true);
    }
  }

  function onHexPointerMove(e: PointerEvent) {
    tipX = e.clientX;
    tipY = e.clientY;
  }

  function stopDrag() {
    dragButton = null;
    lastDraggedKey = '';
  }

  function pickBrushBee(code: string) {
    brushBee = code;
    tool = 'paint';
  }

  function addDesiredBee(code: string) {
    const cnt = clampInt(desiredCount, 1, 50);
    const idx = desiredBees.findIndex((d) => d.bee === code && d.gifted === desiredGifted);
    if (idx !== -1) {
      const next = desiredBees.slice();
      next[idx] = { ...next[idx], min_count: cnt };
      desiredBees = next;
    } else {
      desiredBees = [...desiredBees, { bee: code, gifted: desiredGifted, min_count: cnt }];
    }
    showDesiredPicker = false;
    desiredSearch = '';
    resetPlayback();
    persistAutosave();
  }

  function removeDesiredBee(idx: number) {
    desiredBees = desiredBees.filter((_, i) => i !== idx);
    resetPlayback();
    persistAutosave();
  }

  function addRemoveBee(code: string) {
    const owned = ownedCountByBee.get(code)?.total ?? 1;
    const cnt = clampInt(removeCount, 1, Math.max(1, owned));
    const idx = removeBees.findIndex((r) => r.bee === code);
    if (idx !== -1) {
      const next = removeBees.slice();
      next[idx] = { ...next[idx], count: cnt };
      removeBees = next;
    } else {
      removeBees = [...removeBees, { bee: code, count: cnt }];
    }
    showRemovePicker = false;
    removeSearch = '';
    resetPlayback();
    persistAutosave();
  }

  function removeRemoveBee(idx: number) {
    removeBees = removeBees.filter((_, i) => i !== idx);
    resetPlayback();
    persistAutosave();
  }

  function applyHiveDsl() {
    errorMsg = '';
    try {
      grid = decodeHive(hiveDslInput);
      syncDslFromGrid();
      resetPlayback();
      persistAutosave();
      scheduleAutoScan(true);
      statusMsg = 'Улей обновлён из DSL.';
    } catch (e) {
      errorMsg = e instanceof Error ? e.message : String(e);
    }
  }

  function clearHive() {
    grid = makeEmptyGrid();
    syncDslFromGrid();
    locked = new Set();
    replaceable = new Set();
    mustRemove = new Set();
    removeBees = [];
    liveCombos = [];
    lastComboKeys = new Set();
    advisorResult = null;
    previewAdviceIdx = null;
    resetPlayback();
    persistAutosave();
    statusMsg = 'Улей очищен.';
  }

  function loadSampleHive() {
    const dsl = sampleBlueHiveDsl();
    hiveDslInput = dsl;
    grid = decodeHive(dsl);
    locked = new Set();
    mustRemove = new Set();
    removeBees = [];
    replaceable = new Set([
      'c1r1', 'c2r1', 'c3r1', 'c4r1', 'c5r1',
      'c1r2', 'c2r2', 'c3r2', 'c4r2', 'c5r2'
    ]);
    advisorResult = null;
    previewAdviceIdx = null;
    resetPlayback();
    persistAutosave();
    scheduleAutoScan(true);
    statusMsg = 'Загружен пример синего улья.';
  }

  function markAllReplaceable() {
    const next = new Set<string>();
    for (let r = 0; r < HIVE_ROWS; r++) {
      for (let c = 0; c < HIVE_COLS; c++) {
        const k = slotKey(c, r);
        if (grid[r][c] && !locked.has(k)) next.add(k);
      }
    }
    replaceable = next;
    resetPlayback();
    persistAutosave();
  }

  function clearMarks() {
    locked = new Set();
    replaceable = new Set();
    mustRemove = new Set();
    removeBees = [];
    resetPlayback();
    persistAutosave();
  }

  function toggleCombo(id: string) {
    const next = new Set(selectedCombos);
    if (next.has(id)) next.delete(id);
    else next.add(id);
    selectedCombos = next;
    persistAutosave();
  }

  function fmtHoney(v: number): string {
    const a = Math.abs(v);
    if (a >= 1e12) return `${(v / 1e12).toFixed(2)}T`;
    if (a >= 1e9) return `${(v / 1e9).toFixed(2)}B`;
    if (a >= 1e6) return `${(v / 1e6).toFixed(2)}M`;
    if (a >= 1e3) return `${(v / 1e3).toFixed(1)}K`;
    return `${v.toFixed(0)}`;
  }

  function stepLabel(kind: string): string {
    if (kind === 'swap') return 'SW';
    if (kind === 'roll') return 'RJ';
    if (kind === 'mutate') return 'MT';
    return 'LK';
  }

  async function runSolve() {
    errorMsg = '';
    statusMsg = '';
    stopAutoPlay();
    if (
      selectedCombos.size === 0 &&
      desiredBees.length === 0 &&
      mustRemove.size === 0 &&
      removeBees.length === 0
    ) {
      errorMsg = 'Добавь цель: комбо, нужную пчелу или кого удалить.';
      tab = 'goals';
      return;
    }
    solving = true;
    try {
      const res = await fetch('/api/solve', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          hive_dsl: encodeHive(grid),
          combo_ids: Array.from(selectedCombos),
          desired_bees: desiredBees,
          remove_bees: removeBees,
          locked_slots: Array.from(locked),
          replaceable_slots: Array.from(replaceable),
          must_remove_slots: Array.from(mustRemove),
          preserve_existing_combos: preserveExisting,
          free_swappers: clampInt(availableSwappers, 0, 50),
          shop_swappers_bought: 0,
          ticket_honey_equiv: PRIORITY_TICKET_HONEY[priorityMode],
          time_limit_ms: 5000
        })
      });
      const data: SolveResponse = await res.json();
      if (!data.ok) {
        errorMsg = data.error ?? 'Решение не найдено';
        return;
      }
      solveResult = data;
      stepIndex = data.actions.length > 0 ? data.actions.length - 1 : -1;
      animNonce++;
      tab = 'plan';
    } catch (e) {
      errorMsg = String(e);
    } finally {
      solving = false;
    }
  }

  async function copyText(text: string, label: string) {
    try {
      await navigator.clipboard.writeText(text);
      statusMsg = `Скопировано: ${label}`;
    } catch {
      errorMsg = 'Не удалось скопировать.';
    }
  }

  function showPngWip() {
    statusMsg = 'Импорт улья из скриншота PNG в разработке (WIP).';
  }

  onMount(async () => {
    try {
      const rawSaves = localStorage.getItem(STORAGE_SAVES);
      if (rawSaves) savedBuilds = JSON.parse(rawSaves) as SavedBuild[];
      const rawAuto = localStorage.getItem(STORAGE_AUTOSAVE);
      if (rawAuto) {
        const auto = JSON.parse(rawAuto) as SavedBuild;
        applyBuild(auto, true);
      }
    } catch {
      // ignore corrupted local storage
    }
    hydrated = true;

    try {
      const res = await fetch('/api/meta');
      meta = await res.json();
      await runLiveScan(true);
    } catch (e) {
      errorMsg = `bss-server недоступен: ${e}`;
    }
  });

  onDestroy(() => {
    stopAutoPlay();
    if (comboToastTimer) window.clearTimeout(comboToastTimer);
    if (scanTimer) window.clearTimeout(scanTimer);
  });
</script>

<svelte:window onpointerup={stopDrag} onblur={stopDrag} />

<div class="shell">
  <header class="topbar">
    <div class="brand">
      <div class="brand-mark">
        <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2">
          <path d="M12 2 20 6.5v11L12 22 4 17.5v-11L12 2Z" />
        </svg>
      </div>
      <span>buttybuilder</span>
    </div>

    <div class="actions">
      <button class="ghost" onclick={clearHive} title="Пустой улей (50 сот)">Пустой</button>
      <button class="ghost" onclick={loadSampleHive} title="Загрузить пример синего улья">Синий</button>
      <button onclick={showPngWip} title="Скоро: распознавание скриншота улья">
        <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round">
          <rect x="3" y="4" width="18" height="16" rx="2" />
          <circle cx="9" cy="10" r="1.5" />
          <path d="m21 15-5-5L5 20" />
        </svg>
        PNG → Улей
        <span class="wip-tag">WIP</span>
      </button>
      <button class="primary" disabled={solving} onclick={runSolve}>
        <svg width="14" height="14" viewBox="0 0 24 24" fill="currentColor">
          <path d="M6 4l15 8-15 8V4z" />
        </svg>
        {solving ? 'Расчёт…' : 'Рассчитать'}
      </button>
    </div>
  </header>

  {#if comboToast}
    <div class="toast combo-pop">
      <span>{comboToast}</span>
      <button class="ghost icon-only" onclick={() => (comboToast = '')}>✕</button>
    </div>
  {:else if errorMsg}
    <div class="toast err">
      <span>{errorMsg}</span>
      <button class="ghost icon-only" onclick={() => (errorMsg = '')}>✕</button>
    </div>
  {:else if statusMsg}
    <div class="toast ok">
      <span>{statusMsg}</span>
      <button class="ghost icon-only" onclick={() => (statusMsg = '')}>✕</button>
    </div>
  {/if}

  <div class="workspace">
    <!-- Left: Hive -->
    <section class="pane">
      <div class="hive-toolbar">
        <div class="tool-group">
          <button
            class={tool === 'paint' ? 'icon-only active' : 'icon-only'}
            title="Кисть (ЛКМ поставить, ПКМ убрать, Shift+ЛКМ переключить ★)"
            aria-label="Кисть"
            onclick={() => (tool = 'paint')}
          >
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round">
              <path d="m9.06 11.9 8.07-8.06a2.85 2.85 0 1 1 4.03 4.03l-8.06 8.08" />
              <path d="M7.07 14.94c-1.66 0-3 1.35-3 3.02 0 1.33-2.5 1.52-2 2.02 1.08 1.1 2.49 2.02 4 2.02 2.2 0 4-1.8 4-4.04a3.01 3.01 0 0 0-3-3.02z" />
            </svg>
          </button>

          <button class={tool === 'lock' ? 'active-lock' : ''} onclick={() => (tool = 'lock')}>
            <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round">
              <rect x="4" y="11" width="16" height="10" rx="2" />
              <path d="M8 11V7a4 4 0 0 1 8 0v4" />
            </svg>
            Замок
            {#if locked.size > 0}<span class="pill-count">{locked.size}</span>{/if}
          </button>

          <button class={tool === 'replace' ? 'active-rj' : ''} onclick={() => (tool = 'replace')}>
            <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
              <path d="M21 12a9 9 0 1 1-2.64-6.36" />
              <path d="M21 3v6h-6" />
            </svg>
            RJ
            {#if replaceable.size > 0}<span class="pill-count">{replaceable.size}</span>{/if}
          </button>

          <button class={tool === 'remove' ? 'active-rm' : ''} onclick={() => (tool = 'remove')}>
            <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round">
              <path d="M3 6h18" />
              <path d="M8 6V4h8v2" />
              <path d="M19 6l-1 14H6L5 6" />
            </svg>
            Удалить
            {#if mustRemove.size > 0}<span class="pill-count">{mustRemove.size}</span>{/if}
          </button>
        </div>
      </div>

      <div class="metrics-bar">
        <div class="metric-cell gold">
          <div class="metric-val">{hiveStats.gifted}</div>
          <div class="metric-lbl">Gifted</div>
        </div>
        <div class="metric-cell gold">
          <div class="metric-val">{hiveStats.giftedTypes}</div>
          <div class="metric-lbl">Видов ★</div>
        </div>
        <div class="metric-cell">
          <div class="metric-val">{hiveStats.types}</div>
          <div class="metric-lbl">Видов</div>
        </div>
        <div class="metric-cell">
          <div class="metric-val">{hiveStats.mutated}</div>
          <div class="metric-lbl">С мут.</div>
        </div>
        <div class="metric-cell combo">
          <div class="metric-val">{displayedCombos.length}</div>
          <div class="metric-lbl">Комбо</div>
        </div>
      </div>

      <div class="hive-stage">
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <svg
          class="hive-svg"
          viewBox={`0 0 ${SVG_W} ${SVG_H}`}
          oncontextmenu={(e) => e.preventDefault()}
          onpointerleave={() => (hoveredKey = null)}
        >
          <defs>
            <filter id="combo-glow" x="-35%" y="-35%" width="170%" height="170%">
              <feGaussianBlur stdDeviation="3.4" result="blur" />
              <feMerge>
                <feMergeNode in="blur" />
                <feMergeNode in="blur" />
                <feMergeNode in="SourceGraphic" />
              </feMerge>
            </filter>

            {#each hexCells as cell (cell.key)}
              <clipPath id={`clip-${cell.key}`}>
                <polygon points={cell.clipPts} />
              </clipPath>
            {/each}

            <clipPath id="fly-hex-clip">
              <polygon points={hexPoints(0, 0, 24.5)} />
            </clipPath>
          </defs>

          <rect
            x="10"
            y="8"
            width={SVG_W - 20}
            height={SVG_H - 16}
            rx="16"
            fill="#14161e"
            stroke="#2a2f3e"
            stroke-width="1.5"
          />

          {#each hexCells as cell (cell.key)}
            <!-- svelte-ignore a11y_no_static_element_interactions -->
            <g
              class="hex-cell"
              onpointerdown={(e) => onHexPointerDown(cell.col, cell.row, e)}
              onpointerenter={(e) => onHexPointerEnter(cell.col, cell.row, e)}
              onpointermove={onHexPointerMove}
              oncontextmenu={(e) => e.preventDefault()}
            >
              <polygon
                points={cell.innerPts}
                fill={cell.fill}
                stroke={cell.bs?.gifted ? '#ffd43b' : '#2d3342'}
                stroke-width={cell.bs?.gifted ? 3.5 : 1.4}
                stroke-linejoin="round"
              />

              {#if cell.bs}
                {#if cell.img}
                  {#key cell.isRollTarget ? `${cell.key}-${animNonce}` : cell.key}
                    <image
                      class={cell.isRollTarget ? 'roll-pop' : ''}
                      href={cell.img}
                      x={cell.cx - HEX_CLIP}
                      y={cell.cy - HEX_CLIP}
                      width={HEX_CLIP * 2}
                      height={HEX_CLIP * 2}
                      preserveAspectRatio="xMidYMid slice"
                      clip-path={`url(#clip-${cell.key})`}
                      onerror={() => markIconBroken(cell.bs!.bee, cell.bs!.gifted)}
                    />
                  {/key}
                {:else}
                  <text
                    x={cell.cx}
                    y={cell.cy + 4}
                    text-anchor="middle"
                    font-size="13"
                    font-weight="700"
                    fill="#dce3ef"
                  >
                    {cell.labelText}
                  </text>
                {/if}

                {#if cell.comboTint}
                  <polygon
                    points={cell.clipPts}
                    fill={cell.comboTint}
                    opacity="0.16"
                    pointer-events="none"
                  />
                {/if}

                {#if cell.isMustRm}
                  <polygon
                    points={cell.clipPts}
                    fill="rgba(255, 110, 48, 0.28)"
                    pointer-events="none"
                  />
                {/if}

                {#if cell.bs.level != null}
                  <text
                    x={cell.cx - 17}
                    y={cell.cy + 7}
                    text-anchor="middle"
                    font-size="12"
                    font-weight="800"
                    stroke="#0c0e13"
                    stroke-width="3"
                    paint-order="stroke"
                    fill={cell.bs.mutation ? cell.mutColor : '#ffffff'}
                  >
                    {cell.bs.level}
                  </text>
                {/if}

                {#if cell.bs.mutation}
                  <text
                    x={cell.cx - 12}
                    y={cell.cy - 14}
                    text-anchor="middle"
                    font-size="8.5"
                    font-weight="700"
                    stroke="#0c0e13"
                    stroke-width="2.5"
                    paint-order="stroke"
                    fill={cell.mutColor}
                  >
                    #{cell.bs.mutation}
                  </text>
                {/if}
              {/if}

              {#if cell.adviceColor}
                <polygon
                  points={cell.outerPts}
                  fill={cell.adviceColor}
                  fill-opacity="0.2"
                  stroke={cell.adviceColor}
                  stroke-width="3.6"
                  stroke-linejoin="round"
                  pointer-events="none"
                />
              {/if}

              {#if cell.isLocked}
                <circle cx={cell.cx + 16} cy={cell.cy - 13} r="7" fill="#d9384a" stroke="#0c0e13" stroke-width="1.5" />
                <text x={cell.cx + 16} y={cell.cy - 10} text-anchor="middle" font-size="8" font-weight="800" fill="#fff">L</text>
              {:else if cell.isMustRm}
                <circle cx={cell.cx + 16} cy={cell.cy - 13} r="7" fill="#e67e22" stroke="#0c0e13" stroke-width="1.5" />
                <text x={cell.cx + 16} y={cell.cy - 9.5} text-anchor="middle" font-size="10" font-weight="800" fill="#fff">×</text>
              {:else if cell.isRep}
                <circle cx={cell.cx + 17} cy={cell.cy - 14} r="4.2" fill="#3bd186" stroke="#0c0e13" stroke-width="1.5" />
              {/if}

              {#if cell.isRollTarget || cell.isMutTarget}
                {#key `ripple-${cell.key}-${animNonce}`}
                  <polygon
                    class="rj-ripple"
                    points={cell.outerPts}
                    fill="none"
                    stroke={cell.isMutTarget ? cell.mutColor : '#3bd186'}
                    stroke-width="3.5"
                    stroke-linejoin="round"
                    pointer-events="none"
                  />
                {/key}
                <polygon
                  points={cell.outerPts}
                  fill="none"
                  stroke={cell.isMutTarget ? cell.mutColor : '#63ffae'}
                  stroke-width="3"
                  stroke-linejoin="round"
                />
              {/if}

              <polygon
                class="hex-hover"
                points={cell.innerPts}
                fill="rgba(255,255,255,0.09)"
                stroke="rgba(255,255,255,0.6)"
                stroke-width="1.5"
              />
            </g>
          {/each}

          {#if comboOutlines.length > 0}
            <g filter="url(#combo-glow)" class="combo-glow-line" pointer-events="none">
              {#each comboOutlines as seg}
                <line
                  x1={seg.x1}
                  y1={seg.y1}
                  x2={seg.x2}
                  y2={seg.y2}
                  stroke={seg.color}
                  stroke-width="4.5"
                  stroke-linecap="round"
                />
              {/each}
            </g>
            <g pointer-events="none">
              {#each comboOutlines as seg}
                <line
                  x1={seg.x1}
                  y1={seg.y1}
                  x2={seg.x2}
                  y2={seg.y2}
                  stroke="#ffffff"
                  stroke-width="1.4"
                  stroke-linecap="round"
                  opacity="0.9"
                />
              {/each}
            </g>
          {/if}

          {#if swapAnim}
            {#key `swap-${animNonce}`}
              <g pointer-events="none">
                <path
                  class="swap-arc-trail"
                  d={swapAnim.pathAB}
                  fill="none"
                  stroke="#4dabf7"
                  stroke-width="9"
                  stroke-linecap="round"
                  opacity="0.35"
                  filter="url(#combo-glow)"
                />
                <path
                  class="swap-arc-trail"
                  d={swapAnim.pathBA}
                  fill="none"
                  stroke="#ffd43b"
                  stroke-width="9"
                  stroke-linecap="round"
                  opacity="0.35"
                  filter="url(#combo-glow)"
                />
                <path
                  class="swap-arc-trail"
                  d={swapAnim.pathAB}
                  fill="none"
                  stroke="#8aeaff"
                  stroke-width="3"
                  stroke-linecap="round"
                />
                <path
                  class="swap-arc-trail"
                  d={swapAnim.pathBA}
                  fill="none"
                  stroke="#ffe680"
                  stroke-width="3"
                  stroke-linecap="round"
                />

                {#each swapAnim.ghostsA as g}
                  <polygon
                    class="ghost-dot"
                    points={g.pts}
                    fill="#63f2ff"
                    style={`opacity: ${g.o}; animation-delay: ${g.delay}ms;`}
                  />
                {/each}
                {#each swapAnim.ghostsB as g}
                  <polygon
                    class="ghost-dot"
                    points={g.pts}
                    fill="#ffd43b"
                    style={`opacity: ${g.o}; animation-delay: ${g.delay}ms;`}
                  />
                {/each}

                <g class="flying-bee" style={`offset-path: path('${swapAnim.pathAB}');`}>
                  <polygon
                    points={hexPoints(0, 0, 26)}
                    fill={swapAnim.fillA}
                    stroke={swapAnim.giftedA ? '#ffd43b' : '#8aeaff'}
                    stroke-width={swapAnim.giftedA ? 3.2 : 2.2}
                    stroke-linejoin="round"
                  />
                  {#if swapAnim.imgA}
                    <image
                      href={swapAnim.imgA}
                      x="-24.5"
                      y="-24.5"
                      width="49"
                      height="49"
                      preserveAspectRatio="xMidYMid slice"
                      clip-path="url(#fly-hex-clip)"
                    />
                  {:else}
                    <text x="0" y="4" text-anchor="middle" font-size="11" font-weight="700" fill="#fff">
                      {swapAnim.codeA}
                    </text>
                  {/if}
                </g>

                <g class="flying-bee reverse" style={`offset-path: path('${swapAnim.pathBA}');`}>
                  <polygon
                    points={hexPoints(0, 0, 26)}
                    fill={swapAnim.fillB}
                    stroke={swapAnim.giftedB ? '#ffd43b' : '#ffe680'}
                    stroke-width={swapAnim.giftedB ? 3.2 : 2.2}
                    stroke-linejoin="round"
                  />
                  {#if swapAnim.imgB}
                    <image
                      href={swapAnim.imgB}
                      x="-24.5"
                      y="-24.5"
                      width="49"
                      height="49"
                      preserveAspectRatio="xMidYMid slice"
                      clip-path="url(#fly-hex-clip)"
                    />
                  {:else}
                    <text x="0" y="4" text-anchor="middle" font-size="11" font-weight="700" fill="#fff">
                      {swapAnim.codeB}
                    </text>
                  {/if}
                </g>

                <rect
                  x={swapAnim.midX - 16}
                  y={swapAnim.midY - 10}
                  width="32"
                  height="20"
                  rx="6"
                  fill="#10131c"
                  stroke="#63f2ff"
                  stroke-width="1.5"
                />
                <text
                  x={swapAnim.midX}
                  y={swapAnim.midY + 4}
                  text-anchor="middle"
                  font-size="10"
                  font-weight="800"
                  fill="#ffffff"
                >
                  SW
                </text>
              </g>
            {/key}
          {/if}
        </svg>

        {#if tool === 'paint'}
          <div class="hint-line">Зажми ЛКМ — рисовать · ПКМ — стирать · Shift+ЛКМ — ★</div>
        {:else}
          <div class="hint-line">Зажми ЛКМ — отметить · ПКМ — снять метку</div>
        {/if}
      </div>

      {#if displayedCombos.length > 0}
        <div class="active-combos-bar">
          {#each displayedCombos as combo, idx}
            <div class="active-combo-chip">
              <span
                class="active-combo-dot"
                style={`background: ${COMBO_COLORS[idx % COMBO_COLORS.length]}; color: ${COMBO_COLORS[idx % COMBO_COLORS.length]};`}
              ></span>
              <div class="active-combo-text">
                <strong>{combo.name}</strong>
                {#if combo.bonus}
                  <span class="active-combo-bonus">— {combo.bonus}</span>
                {/if}
              </div>
            </div>
          {/each}
        </div>
      {/if}

      {#if hiveComposition.length > 0}
        <div class="comp-bar">
          <div class="comp-head">
            <span>Состав улья</span>
            <span class="mono">{hiveStats.total} / 50</span>
          </div>
          <div class="comp-grid">
            {#each hiveComposition as item (item.code)}
              <button
                class="comp-chip"
                title={`Выбрать ${item.name} в кисть`}
                onclick={() => pickBrushBee(item.code)}
              >
                <img src={`/bees/${item.code}.png`} alt={item.name} loading="lazy" />
                <span>{item.name}</span>
                <span class="comp-count">{item.total}</span>
                {#if item.gifted > 0}
                  <span class="comp-star">({item.gifted}★)</span>
                {/if}
              </button>
            {/each}
          </div>
        </div>
      {/if}

      <div class="hive-footer">
        <div class="legend">
          <span class="legend-item"><span class="dot" style="background: #ffd43b"></span>Gifted</span>
          <span class="legend-item"><span class="dot" style="background: #3bd186"></span>RJ</span>
          <span class="legend-item"><span class="dot" style="background: #ff922b"></span>Удалить</span>
          <span class="legend-item"><span class="dot" style="background: #f05a68"></span>Замок</span>
        </div>
        <div class="tool-group">
          <button class="ghost" onclick={markAllReplaceable} style="padding: 4px 7px; font-size: 11px;">
            Все → RJ
          </button>
          <button class="ghost" onclick={clearMarks} style="padding: 4px 7px; font-size: 11px;">
            Сброс меток
          </button>
        </div>
      </div>
    </section>

    <!-- Right: Tabbed Inspector -->
    <section class="pane">
      <div class="tabs">
        <button class={tab === 'bees' ? 'tab active' : 'tab'} onclick={() => (tab = 'bees')}>
          Пчёлы
        </button>
        <button class={tab === 'goals' ? 'tab active' : 'tab'} onclick={() => (tab = 'goals')}>
          Цели
          {#if selectedCombos.size + desiredBees.length + removeBees.length > 0}
            <span class="tab-badge">{selectedCombos.size + desiredBees.length + removeBees.length}</span>
          {/if}
        </button>
        <button class={tab === 'advisor' ? 'tab active' : 'tab'} onclick={() => (tab = 'advisor')}>
          Советник
        </button>
        <button class={tab === 'plan' ? 'tab active' : 'tab'} onclick={() => (tab = 'plan')}>
          План
          {#if solveResult}
            <span class="tab-badge">{solveResult.actions.length}</span>
          {/if}
        </button>
        <button class={tab === 'saves' ? 'tab active' : 'tab'} onclick={() => (tab = 'saves')}>
          Сборки
          {#if savedBuilds.length > 0}
            <span class="tab-badge">{savedBuilds.length}</span>
          {/if}
        </button>
      </div>

      {#if tab === 'bees'}
        <div class="panel-body">
          <div class="chip-bar">
            <button
              class={brushGifted ? 'toggle on' : 'toggle'}
              onclick={() => (brushGifted = !brushGifted)}
            >
              ★ Gifted
            </button>

            <select bind:value={brushMutation} style="height: 36px; padding: 0 10px;">
              {#each MUTATIONS as m}
                <option value={m.code}>{m.label}</option>
              {/each}
            </select>

            <div class="stepper-wrap">
              <span class="stepper-label">Ур.</span>
              <div class="stepper">
                <button
                  type="button"
                  disabled={brushLevel <= 1}
                  onclick={() => (brushLevel = clampInt(brushLevel - 1, 1, 25))}
                >−</button>
                <input
                  type="number"
                  min="1"
                  max="25"
                  bind:value={brushLevel}
                  onblur={() => (brushLevel = clampInt(brushLevel, 1, 25))}
                />
                <button
                  type="button"
                  disabled={brushLevel >= 25}
                  onclick={() => (brushLevel = clampInt(brushLevel + 1, 1, 25))}
                >+</button>
              </div>
            </div>

            <button
              class={brushBee === '.' ? 'active' : 'ghost'}
              onclick={() => pickBrushBee('.')}
              style="height: 36px; padding: 0 12px; margin-left: auto;"
              title="Ластик (или ПКМ по пчеле)"
            >
              Ластик
            </button>
          </div>

          <div class="row">
            <input
              class="search-input"
              type="search"
              placeholder="Поиск пчелы..."
              bind:value={beeSearch}
            />
            <div class="filter-pills">
              <button
                class={colorFilter === 'All' ? 'filter-pill active' : 'filter-pill'}
                onclick={() => (colorFilter = 'All')}
              >
                Все
              </button>
              <button
                class={colorFilter === 'Blue' ? 'filter-pill blue active' : 'filter-pill blue'}
                onclick={() => (colorFilter = 'Blue')}
              >
                <span class="dot" style="background: #4dabf7"></span>
                Синие
              </button>
              <button
                class={colorFilter === 'Red' ? 'filter-pill red active' : 'filter-pill red'}
                onclick={() => (colorFilter = 'Red')}
              >
                <span class="dot" style="background: #ff6b6b"></span>
                Красные
              </button>
              <button
                class={colorFilter === 'Colorless' ? 'filter-pill white active' : 'filter-pill white'}
                onclick={() => (colorFilter = 'Colorless')}
              >
                <span class="dot" style="background: #e9ecef"></span>
                Белые
              </button>
            </div>
          </div>

          <div class="bee-grid">
            {#each filteredBees as b (b.code)}
              <button
                class={brushBee === b.code ? 'bee-tile active' : 'bee-tile'}
                onclick={() => pickBrushBee(b.code)}
              >
                <img
                  class={brushGifted ? 'bee-thumb gifted-ring' : 'bee-thumb'}
                  src={iconUrl(b.code, brushGifted) ?? `/bees/${b.code}.png`}
                  alt={b.name}
                  loading="lazy"
                />
                <div style="min-width: 0;">
                  <div class="bee-name">{b.name.replace(/ Bee$/, '')}</div>
                  <div class="bee-sub">
                    <span class="dot" style={`background: ${RARITY_COLOR[b.rarity]}`}></span>
                    <span>{b.code}</span>
                    {#if b.expected_rj != null}
                      <span>· {b.expected_rj >= 1000 ? `${Math.round(b.expected_rj / 1000)}k` : Math.round(b.expected_rj)} RJ</span>
                    {/if}
                  </div>
                </div>
              </button>
            {/each}
          </div>
        </div>
      {:else if tab === 'goals'}
        <div class="panel-body">
          <div class="settings-box">
            <div class="setting-row">
              <span><strong>Доступно свапперов</strong></span>
              <div class="stepper">
                <button
                  type="button"
                  disabled={availableSwappers <= 0}
                  onclick={() => {
                    availableSwappers = clampInt(availableSwappers - 1, 0, 50);
                    persistAutosave();
                  }}
                >−</button>
                <input
                  type="number"
                  min="0"
                  max="50"
                  bind:value={availableSwappers}
                  onblur={() => {
                    availableSwappers = clampInt(availableSwappers, 0, 50);
                    persistAutosave();
                  }}
                />
                <button
                  type="button"
                  disabled={availableSwappers >= 50}
                  onclick={() => {
                    availableSwappers = clampInt(availableSwappers + 1, 0, 50);
                    persistAutosave();
                  }}
                >+</button>
              </div>
            </div>

            <div class="setting-row">
              <span>Приоритет</span>
              <div class="seg">
                <button
                  class={priorityMode === 'save_swappers' ? 'active' : ''}
                  onclick={() => {
                    priorityMode = 'save_swappers';
                    persistAutosave();
                  }}
                >
                  Меньше свапов
                </button>
                <button
                  class={priorityMode === 'balanced' ? 'active' : ''}
                  onclick={() => {
                    priorityMode = 'balanced';
                    persistAutosave();
                  }}
                >
                  Баланс
                </button>
                <button
                  class={priorityMode === 'save_honey' ? 'active' : ''}
                  onclick={() => {
                    priorityMode = 'save_honey';
                    persistAutosave();
                  }}
                >
                  Меньше RJ
                </button>
              </div>
            </div>

            <div class="setting-row">
              <span>Сохранять активные комбо</span>
              <button
                class={preserveExisting ? 'toggle on' : 'toggle'}
                onclick={() => {
                  preserveExisting = !preserveExisting;
                  persistAutosave();
                }}
              >
                {preserveExisting ? 'Да' : 'Нет'}
              </button>
            </div>
          </div>

          <!-- Mark RJ by bee type (lights up green dots directly on the hive!) -->
          <div>
            <div class="section-head">
              <span>RJ по типу (отмечает на улье)</span>
              <button
                style="padding: 5px 11px; font-size: 12px;"
                onclick={() => (showRjPicker = !showRjPicker)}
              >
                {showRjPicker ? 'Закрыть' : '+ Отметить RJ'}
              </button>
            </div>

            {#if showRjPicker}
              <div class="picker-popover">
                <div class="row" style="margin-bottom: 8px;">
                  <input
                    class="search-input"
                    type="search"
                    placeholder="Найти пчелу из улья..."
                    bind:value={rjSearch}
                  />
                  <div class="stepper">
                    <button
                      type="button"
                      disabled={rjCount <= 1}
                      onclick={() => (rjCount = clampInt(rjCount - 1, 1, 50))}
                    >−</button>
                    <input
                      type="number"
                      min="1"
                      max="50"
                      bind:value={rjCount}
                      onblur={() => (rjCount = clampInt(rjCount, 1, 50))}
                    />
                    <button
                      type="button"
                      disabled={rjCount >= 50}
                      onclick={() => (rjCount = clampInt(rjCount + 1, 1, 50))}
                    >+</button>
                  </div>
                </div>
                {#if filteredRjBees.length === 0}
                  <div class="muted">В текущем улье нет подходящих пчёл.</div>
                {:else}
                  <div class="bee-grid" style="max-height: 190px;">
                    {#each filteredRjBees as item (item.code)}
                      <button class="bee-tile" onclick={() => markRjByType(item.code)}>
                        <img class="bee-thumb" src={`/bees/${item.code}.png`} alt={item.name} loading="lazy" />
                        <div style="min-width: 0;">
                          <div class="bee-name">{item.name}</div>
                          <div class="bee-sub">
                            <span>есть {item.total}</span>
                            {#if item.gifted > 0}
                              <span style="color: var(--gold);">({item.gifted}★)</span>
                            {/if}
                          </div>
                        </div>
                      </button>
                    {/each}
                  </div>
                {/if}
              </div>
            {/if}
          </div>

          <!-- Mandatory remove by bee type -->
          <div>
            <div class="section-head">
              <span>Обязательно убрать по типу</span>
              <button
                style="padding: 5px 11px; font-size: 12px;"
                onclick={() => (showRemovePicker = !showRemovePicker)}
              >
                {showRemovePicker ? 'Закрыть' : '+ Выбрать'}
              </button>
            </div>

            {#if removeBees.length > 0}
              <div class="desired-chips" style="margin-bottom: 8px;">
                {#each removeBees as r, i}
                  <div class="remove-chip">
                    <img src={`/bees/${r.bee}.png`} alt={r.bee} />
                    <span>{shortBeeName(r.bee)} ×{r.count}</span>
                    <button
                      class="ghost icon-only"
                      style="padding: 2px 5px; color: #ffca99;"
                      onclick={() => removeRemoveBee(i)}
                    >
                      ✕
                    </button>
                  </div>
                {/each}
              </div>
            {/if}

            {#if showRemovePicker}
              <div class="picker-popover">
                <div class="row" style="margin-bottom: 8px;">
                  <input
                    class="search-input"
                    type="search"
                    placeholder="Найти пчелу из улья..."
                    bind:value={removeSearch}
                  />
                  <div class="stepper">
                    <button
                      type="button"
                      disabled={removeCount <= 1}
                      onclick={() => (removeCount = clampInt(removeCount - 1, 1, 50))}
                    >−</button>
                    <input
                      type="number"
                      min="1"
                      max="50"
                      bind:value={removeCount}
                      onblur={() => (removeCount = clampInt(removeCount, 1, 50))}
                    />
                    <button
                      type="button"
                      disabled={removeCount >= 50}
                      onclick={() => (removeCount = clampInt(removeCount + 1, 1, 50))}
                    >+</button>
                  </div>
                </div>
                {#if filteredRemoveBees.length === 0}
                  <div class="muted">В текущем улье нет подходящих пчёл.</div>
                {:else}
                  <div class="bee-grid" style="max-height: 190px;">
                    {#each filteredRemoveBees as item (item.code)}
                      <button class="bee-tile" onclick={() => addRemoveBee(item.code)}>
                        <img class="bee-thumb" src={`/bees/${item.code}.png`} alt={item.name} loading="lazy" />
                        <div style="min-width: 0;">
                          <div class="bee-name">{item.name}</div>
                          <div class="bee-sub">
                            <span>есть {item.total}</span>
                            {#if item.gifted > 0}
                              <span style="color: var(--gold);">({item.gifted}★)</span>
                            {/if}
                          </div>
                        </div>
                      </button>
                    {/each}
                  </div>
                {/if}
              </div>
            {/if}
          </div>

          <!-- Desired Bees -->
          <div>
            <div class="section-head">
              <span>Нужные пчёлы</span>
              <button
                style="padding: 5px 11px; font-size: 12px;"
                onclick={() => (showDesiredPicker = !showDesiredPicker)}
              >
                {showDesiredPicker ? 'Закрыть' : '+ Добавить'}
              </button>
            </div>

            {#if desiredBees.length > 0}
              <div class="desired-chips" style="margin-bottom: 8px;">
                {#each desiredBees as d, i}
                  <div class={d.gifted ? 'desired-chip gifted' : 'desired-chip'}>
                    <img
                      class={d.gifted ? 'gifted-ring' : ''}
                      src={iconUrl(d.bee, d.gifted) ?? `/bees/${d.bee}.png`}
                      alt={d.bee}
                    />
                    <span>{shortBeeName(d.bee)}{d.gifted ? ' ★' : ''} ×{d.min_count}</span>
                    <button
                      class="ghost icon-only"
                      style="padding: 2px 5px;"
                      onclick={() => removeDesiredBee(i)}
                    >
                      ✕
                    </button>
                  </div>
                {/each}
              </div>
            {/if}

            {#if showDesiredPicker}
              <div class="picker-popover">
                <div class="row" style="margin-bottom: 8px;">
                  <input
                    class="search-input"
                    type="search"
                    placeholder="Найти пчелу..."
                    bind:value={desiredSearch}
                  />
                  <button
                    class={desiredGifted ? 'toggle on' : 'toggle'}
                    onclick={() => (desiredGifted = !desiredGifted)}
                  >
                    ★ Gifted
                  </button>
                  <div class="stepper">
                    <button
                      type="button"
                      disabled={desiredCount <= 1}
                      onclick={() => (desiredCount = clampInt(desiredCount - 1, 1, 50))}
                    >−</button>
                    <input
                      type="number"
                      min="1"
                      max="50"
                      bind:value={desiredCount}
                      onblur={() => (desiredCount = clampInt(desiredCount, 1, 50))}
                    />
                    <button
                      type="button"
                      disabled={desiredCount >= 50}
                      onclick={() => (desiredCount = clampInt(desiredCount + 1, 1, 50))}
                    >+</button>
                  </div>
                </div>
                <div class="bee-grid" style="max-height: 210px;">
                  {#each filteredDesiredBees as b (b.code)}
                    <button class="bee-tile" onclick={() => addDesiredBee(b.code)}>
                      <img
                        class={desiredGifted ? 'bee-thumb gifted-ring' : 'bee-thumb'}
                        src={iconUrl(b.code, desiredGifted) ?? `/bees/${b.code}.png`}
                        alt={b.name}
                        loading="lazy"
                      />
                      <span class="bee-name">{b.name.replace(/ Bee$/, '')}</span>
                    </button>
                  {/each}
                </div>
              </div>
            {/if}
          </div>

          <!-- All 204 Combos -->
          <div>
            <div class="section-head">
              <span>Комбо ({filteredComboViews.length} / {comboViews.length})</span>
            </div>

            <div class="row" style="margin-bottom: 8px;">
              <input
                class="search-input"
                type="search"
                placeholder="Поиск комбо, бонуса или пчелы..."
                bind:value={comboSearch}
              />
              <div class="filter-pills">
                <button
                  class={comboFilter === 'all' ? 'filter-pill active' : 'filter-pill'}
                  onclick={() => (comboFilter = 'all')}
                >
                  Все
                </button>
                <button
                  class={comboFilter === 'selected' ? 'filter-pill active' : 'filter-pill'}
                  onclick={() => (comboFilter = 'selected')}
                >
                  Выбраны
                </button>
                <button
                  class={comboFilter === 'plain' ? 'filter-pill active' : 'filter-pill'}
                  onclick={() => (comboFilter = 'plain')}
                >
                  Без мут.
                </button>
                <button
                  class={comboFilter === 'gifted' ? 'filter-pill active' : 'filter-pill'}
                  onclick={() => (comboFilter = 'gifted')}
                >
                  Gifted
                </button>
                <button
                  class={comboFilter === 'mutation' ? 'filter-pill active' : 'filter-pill'}
                  onclick={() => (comboFilter = 'mutation')}
                >
                  Мут.
                </button>
              </div>
            </div>

            <div class="combo-grid">
              {#each filteredComboViews as cv (cv.meta.id)}
                <button
                  class={selectedCombos.has(cv.meta.id) ? 'combo-card selected' : 'combo-card'}
                  onclick={() => toggleCombo(cv.meta.id)}
                >
                  <svg class="combo-mini" viewBox={cv.viewBox}>
                    <defs>
                      {#each cv.miniCells as mc, idx}
                        <clipPath id={`mclip-${cv.meta.id}-${idx}`}>
                          <polygon points={mc.pts} />
                        </clipPath>
                      {/each}
                    </defs>
                    {#each cv.miniCells as mc, idx}
                      <polygon
                        points={mc.pts}
                        fill="#202533"
                        stroke={mc.gifted ? '#ffd43b' : '#424b63'}
                        stroke-width={mc.gifted ? 1.8 : 1.2}
                      />
                      <image
                        href={mc.img}
                        x={mc.cx - 9.5}
                        y={mc.cy - 9.5}
                        width="19"
                        height="19"
                        preserveAspectRatio="xMidYMid slice"
                        clip-path={`url(#mclip-${cv.meta.id}-${idx})`}
                      />
                    {/each}
                  </svg>
                  <div class="combo-info">
                    <div class="combo-title">
                      <span>{cv.meta.name}</span>
                      {#if cv.hasGifted}
                        <span style="color: #ffd43b; font-size: 12px;">★</span>
                      {/if}
                      {#if cv.reqMut}
                        <span
                          class="mono"
                          title={cv.reqMutLabel}
                          style={`font-size: 10.5px; padding: 0 5px; border-radius: 4px; border: 1px solid ${cv.reqMutColor}; color: ${cv.reqMutColor};`}
                        >
                          #{cv.reqMut}
                        </span>
                      {/if}
                    </div>
                    {#if cv.meta.bonus}
                      <div class="combo-bonus">{cv.meta.bonus}</div>
                    {/if}
                  </div>
                </button>
              {/each}
            </div>
          </div>
        </div>
      {:else if tab === 'advisor'}
        <div class="panel-body">
          <div class="muted">
            Выбери комбо — советник сравнит все позиции на твоём улье и покажет, кого выгоднее и безопаснее заменить (с защитой Event и уникальных ★).
          </div>

          <div class="row">
            <input
              class="search-input"
              type="search"
              placeholder="Найти комбо для анализа..."
              bind:value={advisorSearch}
            />
          </div>

          <div class="combo-grid" style="max-height: 205px;">
            {#each filteredAdvisorCombos as cv (cv.meta.id)}
              <button
                class={advisorComboId === cv.meta.id ? 'combo-card selected' : 'combo-card'}
                onclick={() => runAdvise(cv.meta.id)}
              >
                <svg class="combo-mini" viewBox={cv.viewBox}>
                  <defs>
                    {#each cv.miniCells as mc, idx}
                      <clipPath id={`aclip-${cv.meta.id}-${idx}`}>
                        <polygon points={mc.pts} />
                      </clipPath>
                    {/each}
                  </defs>
                  {#each cv.miniCells as mc, idx}
                    <polygon
                      points={mc.pts}
                      fill="#202533"
                      stroke={mc.gifted ? '#ffd43b' : '#424b63'}
                      stroke-width={mc.gifted ? 1.8 : 1.2}
                    />
                    <image
                      href={mc.img}
                      x={mc.cx - 9.5}
                      y={mc.cy - 9.5}
                      width="19"
                      height="19"
                      preserveAspectRatio="xMidYMid slice"
                      clip-path={`url(#aclip-${cv.meta.id}-${idx})`}
                    />
                  {/each}
                </svg>
                <div class="combo-info">
                  <div class="combo-title">
                    <span>{cv.meta.name}</span>
                    {#if cv.hasGifted}<span style="color: #ffd43b;">★</span>{/if}
                    {#if cv.reqMut}
                      <span
                        class="mono"
                        style={`font-size: 10.5px; padding: 0 5px; border-radius: 4px; border: 1px solid ${cv.reqMutColor}; color: ${cv.reqMutColor};`}
                      >#{cv.reqMut}</span>
                    {/if}
                  </div>
                  {#if cv.meta.bonus}
                    <div class="combo-bonus">{cv.meta.bonus}</div>
                  {/if}
                </div>
              </button>
            {/each}
          </div>

          {#if advisorLoading}
            <div class="empty-state">Анализирую все позиции…</div>
          {:else if advisorResult}
            <div class="section-head" style="margin-bottom: 0;">
              <span>{advisorResult.combo_name} — топ {advisorResult.options.length}</span>
            </div>
            {#if advisorResult.options.length === 0}
              <div class="empty-state">
                Нет свободных мест (все пересекаются с активными комбо или замками).
              </div>
            {:else}
              <div class="advisor-list">
                {#each advisorResult.options as opt, idx}
                  <!-- svelte-ignore a11y_no_static_element_interactions -->
                  <div
                    class={previewAdviceIdx === idx ? 'advice-card active' : 'advice-card'}
                    onmouseenter={() => (previewAdviceIdx = idx)}
                    onclick={() => (previewAdviceIdx = idx)}
                    onkeydown={() => (previewAdviceIdx = idx)}
                  >
                    <div class="advice-head">
                      <div class="row" style="gap: 7px;">
                        <span class={`verdict-pill ${opt.verdict}`}>
                          {VERDICT_LABEL[opt.verdict]}
                        </span>
                        <span class="mono muted" style="font-size: 12px;">
                          {opt.slots.join(' · ')}
                        </span>
                      </div>
                      <span class="mono muted" style="font-size: 11.5px;">#{idx + 1}</span>
                    </div>

                    <div class="advice-metrics">
                      <span>✓ совпало: <strong>{opt.exact_matches}</strong></span>
                      {#if opt.mutate_only > 0}
                        <span>MT: <strong>{opt.mutate_only}</strong></span>
                      {/if}
                      <span>заменить: <strong>{opt.cells_to_change}</strong></span>
                      {#if opt.swappable_count > 0}
                        <span style="color: #8bc9ff;">можно свап: <strong>{opt.swappable_count}</strong></span>
                      {/if}
                    </div>

                    {#if opt.lost_bees.length > 0}
                      <div class="lost-list">
                        {#each opt.lost_bees as lb}
                          <div class="lost-row">
                            <div class="lost-left">
                              <img src={iconUrl(lb.bee, lb.gifted) ?? `/bees/${lb.bee}.png`} alt={lb.bee} />
                              <span class="mono muted">{lb.slot}</span>
                              <span><strong>{shortBeeName(lb.bee)}{lb.gifted ? ' ★' : ''}</strong></span>
                              <span class="muted">→ {shortBeeName(lb.target_bee)}{lb.target_gifted ? ' ★' : ''}</span>
                            </div>
                            <div class="row" style="gap: 4px;">
                              {#if lb.is_event}
                                <span class="risk-tag danger">EVENT!</span>
                              {:else if lb.is_unique_gifted}
                                <span class="risk-tag danger">УНИК. ★!</span>
                              {:else if lb.is_unique_species}
                                <span class="risk-tag warn">последний вид</span>
                              {:else if lb.is_duplicate}
                                <span class="risk-tag dup">дубль ({lb.gifted ? lb.gifted_in_hive : lb.total_in_hive})</span>
                              {/if}
                              {#if lb.can_swap_from_hive}
                                <span class="risk-tag swap">свап</span>
                              {/if}
                            </div>
                          </div>
                        {/each}
                      </div>
                    {/if}

                    <div class="row" style="justify-content: flex-end; gap: 7px;">
                      <button onclick={() => applyAdviceOption(opt, false)}>
                        Отметить RJ
                      </button>
                      <button class="primary" onclick={() => applyAdviceOption(opt, true)}>
                        Посчитать план
                      </button>
                    </div>
                  </div>
                {/each}
              </div>
            {/if}
          {/if}
        </div>
      {:else if tab === 'plan'}
        <div class="panel-body">
          {#if !solveResult}
            <div class="empty-state">
              Нажми <strong>Рассчитать</strong>, чтобы построить оптимальный план.
            </div>
          {:else}
            <div class="stats">
              <div class="stat">
                <div class="k">Свапперы</div>
                <div class="v">{solveResult.cost.swaps_used}</div>
              </div>
              <div class="stat">
                <div class="k">Тикеты</div>
                <div class="v">{solveResult.cost.swapper_tickets}</div>
              </div>
              <div class="stat">
                <div class="k">Ожид. RJ</div>
                <div class="v">{Math.round(solveResult.cost.expected_rj)}</div>
              </div>
              <div class="stat">
                <div class="k">Мёд (RJ)</div>
                <div class="v">{fmtHoney(solveResult.cost.expected_rj_honey)}</div>
              </div>
            </div>

            {#if solveResult.mutations_needed_list && solveResult.mutations_needed_list.length > 0}
              <div class="mutate-box">
                <div class="mutate-head">
                  Потом нужно мутировать ({solveResult.mutations_needed_list.length})
                </div>
                <div class="suggested-chips">
                  {#each solveResult.mutations_needed_list as mt}
                    <div
                      class="suggested-chip"
                      style={`border-color: ${mutColor(mt.mutation)};`}
                    >
                      <img src={`/bees/${mt.bee}.png`} alt={mt.bee} />
                      <span class="mono" style={`color: ${mutColor(mt.mutation)};`}>{mt.slot}</span>
                      <span>{shortBeeName(mt.bee)}</span>
                      <span class="mono" style={`font-size: 11px; color: ${mutColor(mt.mutation)};`}>
                        → {mt.mutation_name}
                      </span>
                    </div>
                  {/each}
                </div>
              </div>
            {/if}

            {#if solveResult.removed_by_type && solveResult.removed_by_type.length > 0}
              <div class="removed-box">
                <div class="removed-head">
                  Выбраны под удаление по типу ({solveResult.removed_by_type.length})
                </div>
                <div class="suggested-chips">
                  {#each solveResult.removed_by_type as r}
                    <div class="suggested-chip" style="border-color: rgba(255, 152, 56, 0.45);">
                      <img src={iconUrl(r.bee, r.gifted) ?? `/bees/${r.bee}.png`} alt={r.bee} />
                      <span class="mono" style="color: #ffca99;">{r.slot}</span>
                      <span>{shortBeeName(r.bee)}{r.gifted ? ' ★' : ''}</span>
                    </div>
                  {/each}
                </div>
              </div>
            {/if}

            {#if solveResult.remaining_removals.length > 0}
              <div class="toast err" style="border-color: rgba(255,146,43,0.5); color: #ffc68f; background: var(--warn-soft);">
                Свободно под удаление: {solveResult.remaining_removals.join(', ')}
              </div>
            {/if}

            <div class="row" style="justify-content: space-between;">
              <div class="tool-group">
                <button disabled={stepIndex < 0} onclick={() => { stopAutoPlay(); goToStep(-1); }}>◀</button>
                <button disabled={stepIndex < 0} onclick={() => { stopAutoPlay(); goToStep(stepIndex - 1); }}>←</button>
                <button
                  class={playing ? 'active' : ''}
                  disabled={solveResult.actions.length === 0}
                  onclick={toggleAutoPlay}
                >
                  {playing ? '❚❚ Пауза' : '▶ Авто'}
                </button>
                <button
                  disabled={stepIndex >= solveResult.actions.length - 1}
                  onclick={() => { stopAutoPlay(); goToStep(stepIndex + 1); }}
                >→</button>
                <button
                  disabled={stepIndex >= solveResult.actions.length - 1}
                  onclick={() => { stopAutoPlay(); goToStep(solveResult!.actions.length - 1); }}
                >▶</button>
                <span class="muted mono" style="padding: 0 4px;">
                  {stepIndex + 1}/{solveResult.actions.length}
                </span>
              </div>
              <span class="muted mono">
                {solveResult.elapsed_label ?? ''} · {solveResult.nodes_explored} узл.
              </span>
            </div>

            <div class="steps">
              {#if solveResult.actions.length === 0}
                <div class="step-row">Уже собрано — действий не требуется.</div>
              {:else}
                {#each solveResult.actions as act, i}
                  <!-- svelte-ignore a11y_click_events_have_key_events -->
                  <!-- svelte-ignore a11y_no_static_element_interactions -->
                  <div
                    class={i === stepIndex ? 'step-row active' : 'step-row'}
                    onclick={() => { stopAutoPlay(); goToStep(i); }}
                  >
                    <span class="mono">{i + 1}. {act.dsl}</span>
                    <span class={`step-tag ${act.kind}`}>{stepLabel(act.kind)}</span>
                  </div>
                {/each}
              {/if}
            </div>

            <div class="row" style="justify-content: space-between;">
              <button class="primary" onclick={applyPlanToHive}>Применить к улью</button>
              <button onclick={() => copyText(solveResult!.dsl, 'DSL плана')}>
                Копировать DSL
              </button>
            </div>
          {/if}
        </div>
      {:else}
        <div class="panel-body">
          <div class="settings-box">
            <div class="section-head" style="margin-bottom: 0;">
              <span>Сохранить текущий улей</span>
              <span class="mono muted">{hiveStats.total} пчёл · {hiveStats.gifted} ★</span>
            </div>
            <div class="row">
              <input
                class="search-input"
                type="text"
                maxlength="36"
                placeholder="Название (напр. Мой синий)..."
                bind:value={saveName}
              />
              <button class="primary" onclick={saveNamedBuild}>Сохранить</button>
            </div>
            <div class="muted" style="font-size: 12px;">
              «Улей» загрузит только пчёл (не сбросит текущие Цели). «+ Цели» подтянет и сохранённые цели.
            </div>
          </div>

          <div>
            <div class="section-head">
              <span>Сохранённые ульи ({savedBuilds.length})</span>
              <div class="tool-group">
                <button style="padding: 5px 10px; font-size: 12px;" onclick={exportJson}>
                  Экспорт
                </button>
                <button style="padding: 5px 10px; font-size: 12px;" onclick={() => fileInputEl?.click()}>
                  Импорт
                </button>
                <input
                  bind:this={fileInputEl}
                  type="file"
                  accept="application/json"
                  style="display: none;"
                  onchange={importJson}
                />
              </div>
            </div>

            {#if savedBuilds.length === 0}
              <div class="empty-state">
                Пока нет сохранённых ульев. Текущий улей автосохраняется.
              </div>
            {:else}
              <div class="save-list">
                {#each savedBuilds as b (b.id)}
                  <div class="save-item">
                    <div style="min-width: 0; flex: 1;">
                      <div class="save-name">{b.name}</div>
                      <div class="muted" style="font-size: 11.5px; display: flex; gap: 6px; flex-wrap: wrap;">
                        <span>{b.beeCount ?? '?'} пчёл · {b.giftedCount ?? 0} ★</span>
                        {#if (b.selectedCombos?.length ?? 0) + (b.desiredBees?.length ?? 0) > 0}
                          <span class="save-goal-count">
                            {(b.selectedCombos?.length ?? 0) + (b.desiredBees?.length ?? 0)} целей
                          </span>
                        {/if}
                        <span>· {b.updatedAt}</span>
                      </div>
                    </div>
                    <div class="tool-group">
                      <button onclick={() => loadNamedBuild(b, false)}>Улей</button>
                      {#if (b.selectedCombos?.length ?? 0) + (b.desiredBees?.length ?? 0) > 0}
                        <button class="ghost" onclick={() => loadNamedBuild(b, true)} title="Загрузить и улей, и сохранённые цели">
                          + Цели
                        </button>
                      {/if}
                      <button class="ghost icon-only" onclick={() => deleteNamedBuild(b.id)}>✕</button>
                    </div>
                  </div>
                {/each}
              </div>
            {/if}
          </div>

          <div style="border-top: 1px solid var(--border); padding-top: 10px;">
            <div class="row" style="justify-content: space-between;">
              <button class="ghost" style="padding: 5px 9px; font-size: 12.5px;" onclick={() => (showDslBox = !showDslBox)}>
                {showDslBox ? '▾ Скрыть H1 DSL' : '▸ Показать H1 DSL'}
              </button>
              <button style="padding: 5px 10px; font-size: 12px;" onclick={() => copyText(encodeHive(grid), 'H1')}>
                Копировать H1
              </button>
            </div>
            {#if showDslBox}
              <textarea rows="3" style="margin-top: 8px;" bind:value={hiveDslInput}></textarea>
              <div class="row" style="margin-top: 6px; justify-content: flex-end;">
                <button onclick={applyHiveDsl}>Применить в сетку</button>
              </div>
            {/if}
          </div>
        </div>
      {/if}
    </section>
  </div>
</div>

{#if hoveredCell}
  <div class="bee-tooltip" style={tooltipStyle}>
    {#if hoveredCell.bs && hoveredBeeMeta}
      <div class="tip-head">
        <img
          class={hoveredCell.bs.gifted ? 'tip-icon gifted' : 'tip-icon'}
          src={hoveredCell.img ?? `/bees/${hoveredCell.bs.bee}.png`}
          alt={hoveredBeeMeta.name}
        />
        <div style="min-width: 0;">
          <div class="tip-title">{hoveredBeeMeta.name}</div>
          <div class="tip-sub">
            <span class="dot" style={`background: ${BEE_COLOR_HEX[hoveredBeeMeta.color]}`}></span>
            <span>{BEE_COLOR_RU[hoveredBeeMeta.color]}</span>
            <span>·</span>
            <span>{hoveredBeeMeta.rarity}</span>
          </div>
        </div>
      </div>

      <div class="tip-pills">
        <span class="tip-pill mono">{hoveredCell.key}</span>
        {#if hoveredCell.bs.level != null}
          <span class="tip-pill">Ур. {hoveredCell.bs.level}</span>
        {/if}
        {#if hoveredCell.bs.gifted}
          <span class="tip-pill gold">★ Gifted</span>
        {/if}
        {#if hoveredCell.bs.mutation}
          <span
            class="tip-pill"
            style={`border-color: ${hoveredCell.mutColor}; color: ${hoveredCell.mutColor};`}
          >
            {hoveredCell.mutLabel}
          </span>
        {/if}
        {#if hoveredCell.isLocked}
          <span class="tip-pill" style="border-color: #f05a68; color: #ffb0b9;">Замок</span>
        {:else if hoveredCell.isMustRm}
          <span class="tip-pill" style="border-color: #ff922b; color: #ffc68f;">Удалить</span>
        {:else if hoveredCell.isRep}
          <span class="tip-pill" style="border-color: #3bd186; color: #9df0c6;">Можно RJ</span>
        {/if}
      </div>

      {#if hoveredCell.comboName}
        <div class="tip-combo">
          <strong>{hoveredCell.comboName}</strong>
          {#if hoveredCell.comboBonus}
            <div style="color: #8fd3ff; font-size: 11px;">{hoveredCell.comboBonus}</div>
          {/if}
        </div>
      {/if}
    {:else}
      <div class="tip-sub" style="margin-top: 0;">
        <span class="tip-pill mono">{hoveredCell.key}</span>
        <span>Пустой слот</span>
      </div>
    {/if}
  </div>
{/if}