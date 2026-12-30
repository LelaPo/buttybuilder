<script lang="ts">
  import { onMount } from 'svelte';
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
    BeeMeta,
    BeeSlot,
    ComboMeta,
    DesiredBeeInput,
    MetaResponse,
    PlacedCombo,
    Rarity,
    ScanResponse,
    SolveResponse
  } from './lib/types';

  const HEX_R = 34;
  const HEX_INNER = 32;
  const HEX_CLIP = 30.2;
  const DY = Math.sqrt(3) * HEX_R;
  const PAD_X = 24;
  const PAD_Y = 22;
  const SVG_W = PAD_X * 2 + (HIVE_COLS - 1) * (1.5 * HEX_R) + 2 * HEX_R;
  const SVG_H = PAD_Y * 2 + (HIVE_ROWS + 0.5) * DY;

  const COMBO_COLORS = ['#63f2ff', '#ffad4d', '#ff6eb4', '#7dff6b', '#c69bff', '#ffe95e'];

  // Edge index i connects vertex i -> (i+1)%6 on a flat-top hex (SVG y down).
  // Axial neighbor deltas (dq, dr) matching crates/bss-core/src/hex.rs (OddUp).
  const EDGE_NEIGHBORS: [number, number][] = [
    [1, -1], // 0: SE
    [0, -1], // 1: S
    [-1, 0], // 2: SW
    [-1, 1], // 3: NW
    [0, 1],  // 4: N
    [1, 0]   // 5: NE
  ];

  const RARITY_ORDER: Rarity[] = ['Common', 'Rare', 'Epic', 'Legendary', 'Mythic', 'Event'];
  const RARITY_SHORT: Record<Rarity, string> = {
    Common: 'Common',
    Rare: 'Rare',
    Epic: 'Epic',
    Legendary: 'Leg',
    Mythic: 'Mythic',
    Event: 'Event'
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

  // Exact 8 BSS hive-combo mutations with native in-game colors.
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
    isLocked: boolean;
    isRep: boolean;
    isMustRm: boolean;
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

  let meta = $state<MetaResponse | null>(null);
  let beeMap = $derived(new Map((meta?.bees ?? []).map((b) => [b.code, b])));

  let grid = $state<(BeeSlot | null)[][]>(decodeHive(sampleBlueHiveDsl()));
  let hiveDslInput = $state(sampleBlueHiveDsl());

  let locked = $state<Set<string>>(new Set());
  let replaceable = $state<Set<string>>(
    new Set(['c1r1', 'c2r1', 'c3r1', 'c4r1', 'c5r1', 'c1r2', 'c2r2', 'c3r2', 'c4r2', 'c5r2'])
  );
  let mustRemove = $state<Set<string>>(new Set());

  let tab = $state<'bees' | 'goals' | 'plan' | 'dsl'>('bees');
  let tool = $state<'paint' | 'lock' | 'replace' | 'remove'>('paint');

  let brushBee = $state('BY');
  let brushGifted = $state(false);
  let brushMutation = $state('');
  let brushLevel = $state('16');
  let beeSearch = $state('');
  let rarityFilter = $state<Rarity | 'All'>('All');

  let showDesiredPicker = $state(false);
  let desiredSearch = $state('');
  let desiredGifted = $state(false);
  let desiredCount = $state(1);
  let desiredBees = $state<DesiredBeeInput[]>([]);

  let comboSearch = $state('');
  let comboFilter = $state<ComboFilter>('all');
  let selectedCombos = $state<Set<string>>(new Set(['leafy_landmines', 'explosively_cool']));
  let freeSwappers = $state(0);
  let shopBought = $state(0);
  let ticketEquivB = $state(1);

  let solving = $state(false);
  let errorMsg = $state('');
  let statusMsg = $state('');
  let solveResult = $state<SolveResponse | null>(null);
  let scanMatches = $state<PlacedCombo[]>([]);
  let stepIndex = $state(-1);
  let brokenIcons = $state<Set<string>>(new Set());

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
    const giftedKey = `${bee}_gifted`;
    if (gifted && !brokenIcons.has(giftedKey)) {
      return `/bees/${giftedKey}.png`;
    }
    if (!brokenIcons.has(bee)) {
      return `/bees/${bee}.png`;
    }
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

  function slotFill(bs: BeeSlot | null): string {
    if (!bs) return '#1a202c';
    const info = beeMap.get(bs.bee);
    return info ? RARITY_FILL[info.rarity] : '#262e3d';
  }

  function shortBeeName(code: string): string {
    const info = beeMap.get(code);
    if (!info) return code;
    return info.name.replace(/ Bee$/, '');
  }

  let activeGrid = $derived.by(() => {
    if (!solveResult || stepIndex < 0) return grid;
    const snap = solveResult.step_hives[stepIndex];
    return snap ? decodeHive(snap) : grid;
  });

  let activeAction = $derived(
    solveResult && stepIndex >= 0 ? solveResult.actions[stepIndex] ?? null : null
  );

  let displayedCombos = $derived<PlacedCombo[]>(
    solveResult ? solveResult.placements : scanMatches
  );

  let hexCells = $derived.by((): HexCellView[] => {
    const out: HexCellView[] = [];
    for (let i = 0; i < HIVE_ROWS; i++) {
      const row = HIVE_ROWS - 1 - i;
      for (let col = 0; col < HIVE_COLS; col++) {
        const key = slotKey(col, row);
        const { cx, cy } = hexCenter(col, row);
        const bs = activeGrid[row][col];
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
          isLocked: locked.has(key),
          isRep: replaceable.has(key),
          isMustRm: mustRemove.has(key),
          isRollTarget: activeAction?.kind === 'roll' && activeAction.slot === key,
          isMutTarget: activeAction?.kind === 'mutate' && activeAction.slot === key,
          labelText: bs ? `${bs.bee}${bs.gifted ? '*' : ''}` : key
        });
      }
    }
    return out;
  });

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

  let activeArrow = $derived.by(() => {
    if (!activeAction || activeAction.kind !== 'swap' || !activeAction.a || !activeAction.b) {
      return null;
    }
    const pa = parseSlotKey(activeAction.a);
    const pb = parseSlotKey(activeAction.b);
    if (!pa || !pb) return null;
    const ca = hexCenter(pa.col, pa.row);
    const cb = hexCenter(pb.col, pb.row);
    return { x1: ca.cx, y1: ca.cy, x2: cb.cx, y2: cb.cy };
  });

  let filteredBees = $derived.by((): BeeMeta[] => {
    const q = beeSearch.trim().toLowerCase();
    return (meta?.bees ?? []).filter((b) => {
      if (rarityFilter !== 'All' && b.rarity !== rarityFilter) return false;
      if (!q) return true;
      return b.name.toLowerCase().includes(q) || b.code.toLowerCase().includes(q);
    });
  });

  let filteredDesiredBees = $derived.by((): BeeMeta[] => {
    const q = desiredSearch.trim().toLowerCase();
    return (meta?.bees ?? []).filter(
      (b) => !q || b.name.toLowerCase().includes(q) || b.code.toLowerCase().includes(q)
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
      const beeNames = c.cells
        .map((cell) => `${cell.bee} ${shortBeeName(cell.bee)}`)
        .join(' ');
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

  function syncDslFromGrid() {
    hiveDslInput = encodeHive(grid);
  }

  function resetPlayback() {
    solveResult = null;
    stepIndex = -1;
  }

  function onHexClick(col: number, row: number) {
    const key = slotKey(col, row);
    if (tool === 'lock') {
      const next = new Set(locked);
      if (next.has(key)) next.delete(key);
      else {
        next.add(key);
        const rep = new Set(replaceable);
        rep.delete(key);
        replaceable = rep;
        const rm = new Set(mustRemove);
        rm.delete(key);
        mustRemove = rm;
      }
      locked = next;
      resetPlayback();
      return;
    }
    if (tool === 'replace') {
      if (locked.has(key)) return;
      const next = new Set(replaceable);
      if (next.has(key)) next.delete(key);
      else next.add(key);
      replaceable = next;
      resetPlayback();
      return;
    }
    if (tool === 'remove') {
      if (locked.has(key)) return;
      const next = new Set(mustRemove);
      if (next.has(key)) next.delete(key);
      else next.add(key);
      mustRemove = next;
      resetPlayback();
      return;
    }
    const lvlNum = Number(brushLevel);
    const nextBee: BeeSlot | null =
      brushBee === '.'
        ? null
        : {
            bee: brushBee,
            gifted: brushGifted,
            mutation: brushMutation || null,
            level: Number.isFinite(lvlNum) && lvlNum > 0 ? Math.min(25, Math.floor(lvlNum)) : null
          };
    const nextGrid = grid.map((r) => r.slice());
    nextGrid[row][col] = nextBee;
    grid = nextGrid;
    syncDslFromGrid();
    resetPlayback();
  }

  function pickBrushBee(code: string) {
    brushBee = code;
    tool = 'paint';
  }

  function addDesiredBee(code: string) {
    const cnt = Math.max(1, Math.min(50, Math.floor(Number(desiredCount) || 1)));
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
  }

  function removeDesiredBee(idx: number) {
    desiredBees = desiredBees.filter((_, i) => i !== idx);
    resetPlayback();
  }

  function applyHiveDsl() {
    errorMsg = '';
    try {
      grid = decodeHive(hiveDslInput);
      syncDslFromGrid();
      resetPlayback();
      statusMsg = 'Улей обновлён из DSL.';
    } catch (e) {
      errorMsg = e instanceof Error ? e.message : String(e);
    }
  }

  function loadSampleHive() {
    const dsl = sampleBlueHiveDsl();
    hiveDslInput = dsl;
    grid = decodeHive(dsl);
    locked = new Set();
    mustRemove = new Set();
    replaceable = new Set([
      'c1r1', 'c2r1', 'c3r1', 'c4r1', 'c5r1',
      'c1r2', 'c2r2', 'c3r2', 'c4r2', 'c5r2'
    ]);
    resetPlayback();
    scanMatches = [];
    errorMsg = '';
    statusMsg = 'Пример загружен.';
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
  }

  function clearMarks() {
    locked = new Set();
    replaceable = new Set();
    mustRemove = new Set();
    resetPlayback();
  }

  function toggleCombo(id: string) {
    const next = new Set(selectedCombos);
    if (next.has(id)) next.delete(id);
    else next.add(id);
    selectedCombos = next;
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

  async function runScan() {
    errorMsg = '';
    statusMsg = '';
    try {
      const res = await fetch('/api/scan', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ hive_dsl: encodeHive(grid) })
      });
      const data: ScanResponse = await res.json();
      if (!data.ok) {
        errorMsg = data.error ?? 'Ошибка сканирования';
        return;
      }
      solveResult = null;
      stepIndex = -1;
      scanMatches = data.matches;
      statusMsg = `Активных комбо: ${data.matches.length}`;
    } catch (e) {
      errorMsg = String(e);
    }
  }

  async function runSolve() {
    errorMsg = '';
    statusMsg = '';
    if (selectedCombos.size === 0 && desiredBees.length === 0 && mustRemove.size === 0) {
      errorMsg = 'Добавь цель: комбо, пчелу или слот на удаление.';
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
          locked_slots: Array.from(locked),
          replaceable_slots: Array.from(replaceable),
          must_remove_slots: Array.from(mustRemove),
          free_swappers: Number(freeSwappers) || 0,
          shop_swappers_bought: Number(shopBought) || 0,
          ticket_honey_equiv: Math.max(0, Number(ticketEquivB) || 0) * 1e9
        })
      });
      const data: SolveResponse = await res.json();
      if (!data.ok) {
        errorMsg = data.error ?? 'Решение не найдено';
        return;
      }
      solveResult = data;
      stepIndex = data.actions.length > 0 ? data.actions.length - 1 : -1;
      tab = 'plan';
      statusMsg = '';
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

  onMount(async () => {
    try {
      const res = await fetch('/api/meta');
      meta = await res.json();
    } catch (e) {
      errorMsg = `bss-server недоступен: ${e}`;
    }
  });
</script>

<div class="shell">
  <header class="topbar">
    <div class="brand">
      <div class="brand-mark">
        <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2">
          <path d="M12 2 20 6.5v11L12 22 4 17.5v-11L12 2Z" />
        </svg>
      </div>
      <span>buttybuilder</span>
    </div>

    <div class="actions">
      <button class="ghost" onclick={loadSampleHive} title="Загрузить пример улья">
        <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round">
          <rect x="3" y="3" width="7" height="7" rx="1" />
          <rect x="14" y="3" width="7" height="7" rx="1" />
          <rect x="3" y="14" width="7" height="7" rx="1" />
          <rect x="14" y="14" width="7" height="7" rx="1" />
        </svg>
        Пример
      </button>
      <button onclick={runScan} title="Найти текущие комбо">
        <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round">
          <circle cx="11" cy="11" r="7" />
          <path d="m20 20-3.5-3.5" />
        </svg>
        Скан
      </button>
      <button class="primary" disabled={solving} onclick={runSolve}>
        <svg width="14" height="14" viewBox="0 0 24 24" fill="currentColor">
          <path d="M6 4l15 8-15 8V4z" />
        </svg>
        {solving ? 'Расчёт…' : 'Рассчитать'}
      </button>
    </div>
  </header>

  {#if errorMsg}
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
    <!-- Left: Native-style BSS Hive -->
    <section class="pane">
      <div class="hive-toolbar">
        <div class="tool-group">
          <button
            class={tool === 'paint' ? 'icon-only active' : 'icon-only'}
            title="Кисть"
            aria-label="Кисть"
            onclick={() => (tool = 'paint')}
          >
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round">
              <path d="m9.06 11.9 8.07-8.06a2.85 2.85 0 1 1 4.03 4.03l-8.06 8.08" />
              <path d="M7.07 14.94c-1.66 0-3 1.35-3 3.02 0 1.33-2.5 1.52-2 2.02 1.08 1.1 2.49 2.02 4 2.02 2.2 0 4-1.8 4-4.04a3.01 3.01 0 0 0-3-3.02z" />
            </svg>
          </button>

          <button
            class={tool === 'lock' ? 'active-lock' : ''}
            onclick={() => (tool = 'lock')}
          >
            <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round">
              <rect x="4" y="11" width="16" height="10" rx="2" />
              <path d="M8 11V7a4 4 0 0 1 8 0v4" />
            </svg>
            Замок
            {#if locked.size > 0}<span class="pill-count">{locked.size}</span>{/if}
          </button>

          <button
            class={tool === 'replace' ? 'active-rj' : ''}
            onclick={() => (tool = 'replace')}
          >
            <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
              <path d="M21 12a9 9 0 1 1-2.64-6.36" />
              <path d="M21 3v6h-6" />
            </svg>
            RJ
            {#if replaceable.size > 0}<span class="pill-count">{replaceable.size}</span>{/if}
          </button>

          <button
            class={tool === 'remove' ? 'active-rm' : ''}
            onclick={() => (tool = 'remove')}
          >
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

      <div class="hive-stage">
        <svg class="hive-svg" viewBox={`0 0 ${SVG_W} ${SVG_H}`}>
          <defs>
            <marker
              id="swap-arrow"
              viewBox="0 0 10 10"
              refX="7"
              refY="5"
              markerWidth="6.5"
              markerHeight="6.5"
              orient="auto-start-reverse"
            >
              <path d="M 0 1 L 10 5 L 0 9 z" fill="#ffffff" />
            </marker>

            {#each hexCells as cell (cell.key)}
              <clipPath id={`clip-${cell.key}`}>
                <polygon points={cell.clipPts} />
              </clipPath>
            {/each}
          </defs>

          <rect
            x="10"
            y="8"
            width={SVG_W - 20}
            height={SVG_H - 16}
            rx="16"
            fill="#151b26"
            stroke="#263044"
            stroke-width="1.5"
          />

          {#each hexCells as cell (cell.key)}
            <!-- svelte-ignore a11y_click_events_have_key_events -->
            <!-- svelte-ignore a11y_no_static_element_interactions -->
            <g class="hex-cell" onclick={() => onHexClick(cell.col, cell.row)}>
              <title>{cell.key}{cell.bs ? ` · ${shortBeeName(cell.bs.bee)}${cell.bs.gifted ? ' (Gifted)' : ''}` : ''}</title>

              <polygon
                points={cell.innerPts}
                fill={cell.fill}
                stroke={cell.bs?.gifted ? '#f4c430' : '#2d3545'}
                stroke-width={cell.bs?.gifted ? 3.2 : 1.5}
                stroke-linejoin="round"
              />

              {#if cell.bs}
                {#if cell.img}
                  <image
                    href={cell.img}
                    x={cell.cx - HEX_CLIP}
                    y={cell.cy - HEX_CLIP}
                    width={HEX_CLIP * 2}
                    height={HEX_CLIP * 2}
                    preserveAspectRatio="xMidYMid slice"
                    clip-path={`url(#clip-${cell.key})`}
                    onerror={() => markIconBroken(cell.bs!.bee, cell.bs!.gifted)}
                  />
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

                {#if cell.isMustRm}
                  <polygon
                    points={cell.clipPts}
                    fill="rgba(245, 110, 48, 0.24)"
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
                    stroke="#0d1016"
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
                    stroke="#0d1016"
                    stroke-width="2.5"
                    paint-order="stroke"
                    fill={cell.mutColor}
                  >
                    #{cell.bs.mutation}
                  </text>
                {/if}
              {:else}
                <text
                  x={cell.cx}
                  y={cell.cy + 3.5}
                  text-anchor="middle"
                  font-size="9"
                  fill="#495670"
                >
                  {cell.key}
                </text>
              {/if}

              {#if cell.isLocked}
                <circle cx={cell.cx + 16} cy={cell.cy - 13} r="7" fill="#d9384a" stroke="#0d1016" stroke-width="1.5" />
                <text x={cell.cx + 16} y={cell.cy - 10} text-anchor="middle" font-size="8" font-weight="800" fill="#fff">L</text>
              {:else if cell.isMustRm}
                <circle cx={cell.cx + 16} cy={cell.cy - 13} r="7" fill="#e67e22" stroke="#0d1016" stroke-width="1.5" />
                <text x={cell.cx + 16} y={cell.cy - 9.5} text-anchor="middle" font-size="10" font-weight="800" fill="#fff">×</text>
              {:else if cell.isRep}
                <circle cx={cell.cx + 17} cy={cell.cy - 14} r="4.2" fill="#36c982" stroke="#0d1016" stroke-width="1.5" />
              {/if}

              {#if cell.isRollTarget || cell.isMutTarget}
                <polygon
                  points={cell.outerPts}
                  fill="none"
                  stroke="#ffffff"
                  stroke-width="3"
                  stroke-linejoin="round"
                />
              {/if}

              <polygon
                class="hex-hover"
                points={cell.innerPts}
                fill="rgba(255,255,255,0.08)"
                stroke="rgba(255,255,255,0.55)"
                stroke-width="1.5"
              />
            </g>
          {/each}

          {#each comboOutlines as seg}
            <line
              x1={seg.x1}
              y1={seg.y1}
              x2={seg.x2}
              y2={seg.y2}
              stroke={seg.color}
              stroke-width="3.2"
              stroke-linecap="round"
              pointer-events="none"
            />
          {/each}

          {#if activeArrow}
            <line
              x1={activeArrow.x1}
              y1={activeArrow.y1}
              x2={activeArrow.x2}
              y2={activeArrow.y2}
              stroke="#ffffff"
              stroke-width="3.5"
              stroke-linecap="round"
              marker-start="url(#swap-arrow)"
              marker-end="url(#swap-arrow)"
              pointer-events="none"
            />
          {/if}
        </svg>
      </div>

      <div class="hive-footer">
        <div class="legend">
          <span class="legend-item"><span class="dot" style="background: #f4c430"></span>Gifted</span>
          <span class="legend-item"><span class="dot" style="background: #36c982"></span>RJ</span>
          <span class="legend-item"><span class="dot" style="background: #e67e22"></span>Удалить</span>
          <span class="legend-item"><span class="dot" style="background: #d9384a"></span>Замок</span>
        </div>
        <div class="tool-group">
          <button class="ghost" onclick={markAllReplaceable} style="padding: 4px 7px; font-size: 11px;">
            Все → RJ
          </button>
          <button class="ghost" onclick={clearMarks} style="padding: 4px 7px; font-size: 11px;">
            Сброс
          </button>
        </div>
      </div>
    </section>

    <!-- Right: Clean Tabbed Inspector -->
    <section class="pane">
      <div class="tabs">
        <button class={tab === 'bees' ? 'tab active' : 'tab'} onclick={() => (tab = 'bees')}>
          Пчёлы
        </button>
        <button class={tab === 'goals' ? 'tab active' : 'tab'} onclick={() => (tab = 'goals')}>
          Цели
          {#if selectedCombos.size + desiredBees.length > 0}
            <span class="tab-badge">{selectedCombos.size + desiredBees.length}</span>
          {/if}
        </button>
        <button class={tab === 'plan' ? 'tab active' : 'tab'} onclick={() => (tab = 'plan')}>
          План
          {#if solveResult}
            <span class="tab-badge">{solveResult.actions.length}</span>
          {/if}
        </button>
        <button class={tab === 'dsl' ? 'tab active' : 'tab'} onclick={() => (tab = 'dsl')}>
          DSL
        </button>
      </div>

      {#if tab === 'bees'}
        <div class="panel-body">
          <div class="chip-bar">
            <button
              class={brushBee === '.' ? 'active' : ''}
              onclick={() => pickBrushBee('.')}
              style="padding: 5px 9px; font-size: 12px;"
            >
              Пусто
            </button>
            <button
              class={brushGifted ? 'toggle on' : 'toggle'}
              onclick={() => (brushGifted = !brushGifted)}
            >
              ★ Gifted
            </button>
            <select bind:value={brushMutation} style="padding: 5px 8px; font-size: 12px;">
              {#each MUTATIONS as m}
                <option value={m.code}>{m.label}</option>
              {/each}
            </select>
            <input
              type="number"
              min="1"
              max="25"
              bind:value={brushLevel}
              title="Уровень"
              style="width: 58px; padding: 5px 7px; font-size: 12px;"
            />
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
                class={rarityFilter === 'All' ? 'filter-pill active' : 'filter-pill'}
                onclick={() => (rarityFilter = 'All')}
              >
                Все
              </button>
              {#each RARITY_ORDER as r}
                <button
                  class={rarityFilter === r ? 'filter-pill active' : 'filter-pill'}
                  onclick={() => (rarityFilter = r)}
                >
                  {RARITY_SHORT[r]}
                </button>
              {/each}
            </div>
          </div>

          <div class="bee-grid">
            {#each filteredBees as b (b.code)}
              <button
                class={brushBee === b.code ? 'bee-tile active' : 'bee-tile'}
                onclick={() => pickBrushBee(b.code)}
              >
                <img
                  class="bee-thumb"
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
          <!-- Desired Bees -->
          <div>
            <div class="section-head">
              <span>Нужные пчёлы</span>
              <button
                style="padding: 4px 9px; font-size: 11px;"
                onclick={() => (showDesiredPicker = !showDesiredPicker)}
              >
                {showDesiredPicker ? 'Закрыть' : '+ Добавить'}
              </button>
            </div>

            {#if desiredBees.length > 0}
              <div class="desired-chips" style="margin-bottom: 8px;">
                {#each desiredBees as d, i}
                  <div class="desired-chip">
                    <img
                      src={iconUrl(d.bee, d.gifted) ?? `/bees/${d.bee}.png`}
                      alt={d.bee}
                    />
                    <span>{shortBeeName(d.bee)}{d.gifted ? ' ★' : ''} ×{d.min_count}</span>
                    <button
                      class="ghost icon-only"
                      style="padding: 1px 4px;"
                      onclick={() => removeDesiredBee(i)}
                    >
                      ✕
                    </button>
                  </div>
                {/each}
              </div>
            {:else if !showDesiredPicker}
              <div class="muted">Не задано — считаются только выбранные комбо.</div>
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
                  <input
                    type="number"
                    min="1"
                    max="50"
                    bind:value={desiredCount}
                    style="width: 58px;"
                    title="Минимум штук"
                  />
                </div>
                <div class="bee-grid" style="max-height: 190px;">
                  {#each filteredDesiredBees as b (b.code)}
                    <button class="bee-tile" onclick={() => addDesiredBee(b.code)}>
                      <img
                        class="bee-thumb"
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

          <!-- All 204 Combos with instant search & filters -->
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

            <div class="combo-grid" style="max-height: 360px; overflow-y: auto; padding-right: 4px;">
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
                        fill="#1f2838"
                        stroke={mc.gifted ? '#f4c430' : '#435069'}
                        stroke-width="1.3"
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
                  <div style="min-width: 0; flex: 1;">
                    <div class="combo-title" style="display: flex; align-items: center; gap: 5px; flex-wrap: wrap;">
                      <span>{cv.meta.name}</span>
                      {#if cv.hasGifted}
                        <span style="color: #f4c430; font-size: 11px;" title="Требуются Gifted">★</span>
                      {/if}
                      {#if cv.reqMut}
                        <span
                          class="mono"
                          title={cv.reqMutLabel}
                          style={`font-size: 10px; padding: 0 4px; border-radius: 4px; border: 1px solid ${cv.reqMutColor}; color: ${cv.reqMutColor};`}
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

          <!-- Compact budget -->
          <div>
            <div class="section-head"><span>Бюджет</span></div>
            <div class="budget-grid">
              <div class="field">
                <label for="free-sw">Беспл. свапперы</label>
                <input id="free-sw" type="number" min="0" bind:value={freeSwappers} />
              </div>
              <div class="field">
                <label for="bought-sw">Куплено в шопе</label>
                <input id="bought-sw" type="number" min="0" bind:value={shopBought} />
              </div>
              <div class="field">
                <label for="ticket-eq">1 тикет = B мёда</label>
                <input id="ticket-eq" type="number" min="0" step="0.5" bind:value={ticketEquivB} />
              </div>
            </div>
          </div>
        </div>
      {:else if tab === 'plan'}
        <div class="panel-body">
          {#if !solveResult}
            <div class="empty-state">
              Нажми <strong>Рассчитать</strong> вверху, чтобы получить план.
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
              <div class="stat">
                <div class="k">Итого экв.</div>
                <div class="v" style="color: var(--gold)">{fmtHoney(solveResult.cost.total_honey_equiv)}</div>
              </div>
            </div>

            {#if solveResult.remaining_removals.length > 0}
              <div class="toast err" style="border-color: rgba(245,146,62,0.5); color: #ffc28a; background: var(--warn-soft);">
                Свободно под удаление: {solveResult.remaining_removals.join(', ')}
              </div>
            {/if}

            <div class="row" style="justify-content: space-between;">
              <div class="tool-group">
                <button disabled={stepIndex < 0} onclick={() => (stepIndex = -1)}>◀</button>
                <button
                  disabled={stepIndex < 0}
                  onclick={() => (stepIndex = Math.max(-1, stepIndex - 1))}
                >
                  ←
                </button>
                <span class="muted mono" style="padding: 0 6px;">
                  {stepIndex + 1}/{solveResult.actions.length}
                </span>
                <button
                  disabled={stepIndex >= solveResult.actions.length - 1}
                  onclick={() =>
                    (stepIndex = Math.min(solveResult!.actions.length - 1, stepIndex + 1))}
                >
                  →
                </button>
                <button
                  disabled={stepIndex >= solveResult.actions.length - 1}
                  onclick={() => (stepIndex = solveResult!.actions.length - 1)}
                >
                  ▶
                </button>
              </div>
              <span class="muted mono">{solveResult.nodes_explored} узлов</span>
            </div>

            <div class="steps">
              {#if solveResult.actions.length === 0}
                <div class="step-row">Действий не требуется.</div>
              {:else}
                {#each solveResult.actions as act, i}
                  <!-- svelte-ignore a11y_click_events_have_key_events -->
                  <!-- svelte-ignore a11y_no_static_element_interactions -->
                  <div
                    class={i === stepIndex ? 'step-row active' : 'step-row'}
                    onclick={() => (stepIndex = i)}
                  >
                    <span class="mono">{i + 1}. {act.dsl}</span>
                    <span class={`step-tag ${act.kind}`}>{stepLabel(act.kind)}</span>
                  </div>
                {/each}
              {/if}
            </div>
          {/if}
        </div>
      {:else}
        <div class="panel-body">
          <div>
            <div class="section-head">
              <span>Улей (H1)</span>
              <div class="tool-group">
                <button style="padding: 4px 8px; font-size: 11px;" onclick={() => copyText(encodeHive(grid), 'H1')}>
                  Копировать
                </button>
                <button style="padding: 4px 8px; font-size: 11px;" onclick={applyHiveDsl}>
                  Применить
                </button>
              </div>
            </div>
            <textarea rows="3" bind:value={hiveDslInput}></textarea>
          </div>

          {#if solveResult}
            <div>
              <div class="section-head">
                <span>План для LLM</span>
                <button style="padding: 4px 8px; font-size: 11px;" onclick={() => copyText(solveResult!.dsl, 'DSL плана')}>
                  Копировать
                </button>
              </div>
              <textarea rows="9" readonly value={solveResult.dsl}></textarea>
            </div>
          {/if}
        </div>
      {/if}
    </section>
  </div>
</div>