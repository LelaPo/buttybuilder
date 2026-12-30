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
  const HEX_INNER = 31.5;
  const DY = Math.sqrt(3) * HEX_R;
  const PAD_X = 24;
  const PAD_Y = 20;
  const SVG_W = PAD_X * 2 + (HIVE_COLS - 1) * (1.5 * HEX_R) + 2 * HEX_R;
  const SVG_H = PAD_Y * 2 + (HIVE_ROWS + 0.5) * DY;

  const COMBO_COLORS = ['#4cf0ff', '#ff9d42', '#ff5ea8', '#8cff5e', '#c28bff', '#ffe75c'];

  const MUTATIONS = [
    { code: '', label: 'Без мутации' },
    { code: 'b', label: 'BAR (#b)' },
    { code: 'a%', label: '% Attack (#a%)' },
    { code: 'a+', label: '+ Attack (#a+)' },
    { code: 'c%', label: '% Convert (#c%)' },
    { code: 'c+', label: '+ Convert (#c+)' },
    { code: 'g%', label: '% Gather (#g%)' },
    { code: 'g+', label: '+ Gather (#g+)' },
    { code: 'e', label: 'Energy (#e)' }
  ];

  const RARITY_BG: Record<Rarity, string> = {
    Common: '#6a5b4a',
    Rare: '#475569',
    Epic: '#8a6d1f',
    Legendary: '#1f7a8c',
    Mythic: '#6941a5',
    Event: '#2d7a4f'
  };

  let meta = $state<MetaResponse | null>(null);
  let beeMap = $derived(new Map((meta?.bees ?? []).map((b) => [b.code, b])));

  let grid = $state<(BeeSlot | null)[][]>(decodeHive(sampleBlueHiveDsl()));
  let hiveDslInput = $state(sampleBlueHiveDsl());

  let locked = $state<Set<string>>(new Set());
  let replaceable = $state<Set<string>>(
    new Set(['c1r1', 'c2r1', 'c3r1', 'c4r1', 'c5r1', 'c1r2', 'c2r2', 'c3r2', 'c4r2', 'c5r2'])
  );
  let mustRemove = $state<Set<string>>(new Set());

  let tool = $state<'paint' | 'lock' | 'replace' | 'remove'>('paint');
  let brushBee = $state('BY');
  let brushGifted = $state(false);
  let brushMutation = $state('');
  let brushLevel = $state('16');

  let desiredBeeCode = $state('MU');
  let desiredBeeGifted = $state(false);
  let desiredBeeCount = $state(1);
  let desiredBees = $state<DesiredBeeInput[]>([]);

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

  let comboStrokeBySlot = $derived.by(() => {
    const map = new Map<string, string>();
    displayedCombos.forEach((p, idx) => {
      const color = COMBO_COLORS[idx % COMBO_COLORS.length];
      for (const s of p.slots) {
        map.set(s, color);
      }
    });
    return map;
  });

  function iconUrl(bs: BeeSlot): string | null {
    const giftedKey = `${bs.bee}_gifted`;
    const normalKey = bs.bee;
    if (bs.gifted && !brokenIcons.has(giftedKey)) {
      return `/bees/${giftedKey}.png`;
    }
    if (!brokenIcons.has(normalKey)) {
      return `/bees/${normalKey}.png`;
    }
    return null;
  }

  function markIconBroken(bs: BeeSlot) {
    const key = bs.gifted && !brokenIcons.has(`${bs.bee}_gifted`) ? `${bs.bee}_gifted` : bs.bee;
    const next = new Set(brokenIcons);
    next.add(key);
    brokenIcons = next;
  }

  function hexCenter(col: number, row: number): { cx: number; cy: number } {
    const cx = PAD_X + col * (1.5 * HEX_R) + HEX_R;
    const cy = PAD_Y + (HIVE_ROWS - 1 - row) * DY + (col % 2 === 1 ? 0 : DY / 2) + DY / 2;
    return { cx, cy };
  }

  function hexPoints(cx: number, cy: number, r: number): string {
    const pts: string[] = [];
    for (let i = 0; i < 6; i++) {
      const a = (Math.PI / 180) * (60 * i);
      pts.push(`${(cx + r * Math.cos(a)).toFixed(1)},${(cy + r * Math.sin(a)).toFixed(1)}`);
    }
    return pts.join(' ');
  }

  function slotFill(bs: BeeSlot | null): string {
    if (!bs) return '#1a202c';
    const info = beeMap.get(bs.bee);
    if (!info) return '#3a4254';
    return RARITY_BG[info.rarity];
  }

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

  function addDesiredBee() {
    const cnt = Math.max(1, Math.min(50, Math.floor(Number(desiredBeeCount) || 1)));
    const idx = desiredBees.findIndex(
      (d) => d.bee === desiredBeeCode && d.gifted === desiredBeeGifted
    );
    if (idx !== -1) {
      const next = desiredBees.slice();
      next[idx] = { ...next[idx], min_count: cnt };
      desiredBees = next;
    } else {
      desiredBees = [
        ...desiredBees,
        { bee: desiredBeeCode, gifted: desiredBeeGifted, min_count: cnt }
      ];
    }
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
      statusMsg = 'Улей загружен из H1 DSL.';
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
    statusMsg = 'Загружен пример синего улья (2 нижних ряда помечены как удаляемые).';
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
      statusMsg = `Найдено активных комбо: ${data.matches.length}`;
    } catch (e) {
      errorMsg = String(e);
    }
  }

  async function runSolve() {
    errorMsg = '';
    statusMsg = '';
    if (selectedCombos.size === 0 && desiredBees.length === 0 && mustRemove.size === 0) {
      errorMsg = 'Укажи хотя бы одно комбо, желаемую пчелу или слот для удаления.';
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
      statusMsg = 'План рассчитан и проверен симулятором (VERIFIED).';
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
      errorMsg = 'Не удалось скопировать в буфер обмена.';
    }
  }

  function comboSummary(c: ComboMeta): string {
    return c.cells.map((cell) => `${cell.bee}${cell.gifted ? '*' : ''}`).join(' + ');
  }

  function beesGrouped(): { rarity: Rarity; items: BeeMeta[] }[] {
    const order: Rarity[] = ['Common', 'Rare', 'Epic', 'Legendary', 'Mythic', 'Event'];
    const all = meta?.bees ?? [];
    return order
      .map((rarity) => ({ rarity, items: all.filter((b) => b.rarity === rarity) }))
      .filter((g) => g.items.length > 0);
  }

  function arrowCoords(): { x1: number; y1: number; x2: number; y2: number } | null {
    if (!activeAction || activeAction.kind !== 'swap' || !activeAction.a || !activeAction.b) {
      return null;
    }
    const pa = parseSlotKey(activeAction.a);
    const pb = parseSlotKey(activeAction.b);
    if (!pa || !pb) return null;
    const ca = hexCenter(pa.col, pa.row);
    const cb = hexCenter(pb.col, pb.row);
    return { x1: ca.cx, y1: ca.cy, x2: cb.cx, y2: cb.cy };
  }

  onMount(async () => {
    try {
      const res = await fetch('/api/meta');
      meta = await res.json();
    } catch (e) {
      errorMsg = `Не удалось подключиться к bss-server: ${e}`;
    }
  });
</script>

<div class="app">
  <header>
    <div>
      <h1>buttybuilder</h1>
      <div class="badge">BSS Beesmas 2026 · 5×10 hex (OddUp) · Rust u64 solver</div>
    </div>
    <div class="row">
      <button onclick={loadSampleHive}>Пример улья</button>
      <button onclick={runScan}>Сканировать комбо</button>
      <button class="primary" disabled={solving} onclick={runSolve}>
        {solving ? 'Считаю...' : 'Рассчитать план'}
      </button>
    </div>
  </header>

  {#if errorMsg}
    <div class="error-box">{errorMsg}</div>
  {/if}
  {#if statusMsg}
    <div class="ok-box" style="margin-bottom: 10px;">{statusMsg}</div>
  {/if}

  <div class="layout">
    <!-- Left: Interactive Hex Hive -->
    <div>
      <div class="card">
        <div class="row" style="margin-bottom: 10px;">
          <button class={tool === 'paint' ? 'active' : ''} onclick={() => (tool = 'paint')}>
            Кисть
          </button>
          <button class={tool === 'lock' ? 'active' : ''} onclick={() => (tool = 'lock')}>
            Замок ({locked.size})
          </button>
          <button class={tool === 'replace' ? 'active' : ''} onclick={() => (tool = 'replace')}>
            Можно RJ ({replaceable.size})
          </button>
          <button class={tool === 'remove' ? 'active' : ''} onclick={() => (tool = 'remove')}>
            Удалить ({mustRemove.size})
          </button>
        </div>

        <div class="hive-wrap">
          <svg class="hive-svg" viewBox={`0 0 ${SVG_W} ${SVG_H}`}>
            <defs>
              <marker
                id="arrow"
                viewBox="0 0 10 10"
                refX="7"
                refY="5"
                markerWidth="7"
                markerHeight="7"
                orient="auto-start-reverse"
              >
                <path d="M 0 1 L 10 5 L 0 9 z" fill="#ffffff" />
              </marker>
            </defs>

            {#each Array.from({ length: HIVE_ROWS }, (_, i) => HIVE_ROWS - 1 - i) as row}
              {#each Array.from({ length: HIVE_COLS }, (_, c) => c) as col}
                {@const key = slotKey(col, row)}
                {@const { cx, cy } = hexCenter(col, row)}
                {@const bs = activeGrid[row][col]}
                {@const isLocked = locked.has(key)}
                {@const isRep = replaceable.has(key)}
                {@const isMustRm = mustRemove.has(key)}
                {@const comboColor = comboStrokeBySlot.get(key)}
                {@const isRollTarget =
                  activeAction?.kind === 'roll' && activeAction.slot === key}
                {@const isMutTarget =
                  activeAction?.kind === 'mutate' && activeAction.slot === key}
                <!-- svelte-ignore a11y_click_events_have_key_events -->
                <!-- svelte-ignore a11y_no_static_element_interactions -->
                <g class="hex-cell" onclick={() => onHexClick(col, row)}>
                  <title>{key}{bs ? ` · ${bs.bee}${bs.gifted ? '*' : ''}` : ' · empty'}</title>
                  <polygon
                    class="hex-base"
                    points={hexPoints(cx, cy, HEX_INNER)}
                    fill={slotFill(bs)}
                    stroke={bs?.gifted ? '#ffd447' : '#2d3748'}
                    stroke-width={bs?.gifted ? 3.5 : 1.5}
                  />
                  {#if isRep && !isMustRm}
                    <polygon
                      points={hexPoints(cx, cy, HEX_INNER - 4)}
                      fill="none"
                      stroke="#4de89b"
                      stroke-width="1.8"
                      stroke-dasharray="4 3"
                    />
                  {/if}
                  {#if isMustRm}
                    <polygon
                      points={hexPoints(cx, cy, HEX_INNER - 4)}
                      fill="none"
                      stroke="#ff9640"
                      stroke-width="2.4"
                      stroke-dasharray="5 2"
                    />
                  {/if}
                  {#if isLocked}
                    <polygon
                      points={hexPoints(cx, cy, HEX_INNER - 4)}
                      fill="none"
                      stroke="#ff5e72"
                      stroke-width="2.4"
                    />
                  {/if}
                  {#if comboColor}
                    <polygon
                      points={hexPoints(cx, cy, HEX_INNER + 1.5)}
                      fill="none"
                      stroke={comboColor}
                      stroke-width="2.8"
                    />
                  {/if}
                  {#if isRollTarget || isMutTarget}
                    <polygon
                      points={hexPoints(cx, cy, HEX_INNER + 2.5)}
                      fill="none"
                      stroke="#ffffff"
                      stroke-width="3.2"
                    />
                  {/if}

                  {#if bs}
                    {@const img = iconUrl(bs)}
                    {#if img}
                      <image
                        href={img}
                        x={cx - 21}
                        y={cy - 22}
                        width="42"
                        height="42"
                        preserveAspectRatio="xMidYMid meet"
                        onerror={() => markIconBroken(bs)}
                      />
                    {:else}
                      <text
                        x={cx}
                        y={cy + 4}
                        text-anchor="middle"
                        font-size="14"
                        font-weight="700"
                        fill="#ffffff"
                      >
                        {bs.bee}{bs.gifted ? '*' : ''}
                      </text>
                    {/if}
                    {#if bs.level != null}
                      <text
                        x={cx}
                        y={cy + 23}
                        text-anchor="middle"
                        font-size="11"
                        font-weight="700"
                        stroke="#111622"
                        stroke-width="2.5"
                        paint-order="stroke"
                        fill={bs.mutation ? '#7cf7ff' : '#ffffff'}
                      >
                        {bs.level}
                      </text>
                    {/if}
                    {#if bs.mutation}
                      <text
                        x={cx}
                        y={cy - 14}
                        text-anchor="middle"
                        font-size="9"
                        font-weight="700"
                        stroke="#111622"
                        stroke-width="2"
                        paint-order="stroke"
                        fill="#7cf7ff"
                      >
                        #{bs.mutation}
                      </text>
                    {/if}
                  {:else}
                    <text
                      x={cx}
                      y={cy + 4}
                      text-anchor="middle"
                      font-size="9"
                      fill="#4c5870"
                    >
                      {key}
                    </text>
                  {/if}

                  {#if isLocked}
                    <text x={cx + 13} y={cy - 10} font-size="9" font-weight="700" stroke="#111622" stroke-width="2" paint-order="stroke" fill="#ff7d8e">L</text>
                  {:else if isMustRm}
                    <text x={cx + 12} y={cy - 10} font-size="10" font-weight="700" stroke="#111622" stroke-width="2" paint-order="stroke" fill="#ff9640">×</text>
                  {/if}
                </g>
              {/each}
            {/each}

            {#if arrowCoords()}
              {@const a = arrowCoords()!}
              <line
                x1={a.x1}
                y1={a.y1}
                x2={a.x2}
                y2={a.y2}
                stroke="#ffffff"
                stroke-width="3.5"
                marker-start="url(#arrow)"
                marker-end="url(#arrow)"
              />
            {/if}
          </svg>
        </div>

        <div class="row" style="margin-top: 10px; justify-content: space-between;">
          <button onclick={markAllReplaceable}>Все в удаляемые</button>
          <button onclick={clearMarks}>Сбросить метки</button>
        </div>

        <div class="legend">
          <span>🟡 gifted</span>
          <span>🟢 можно RJ</span>
          <span>🟠 удалить</span>
          <span>🔴 замок</span>
        </div>
      </div>
    </div>

    <!-- Right: Controls, Desired Bees, Combos, Solution, LLM DSL -->
    <div>
      <div class="card">
        <h2>1. Кисть</h2>
        <div class="row">
          <select bind:value={brushBee} style="min-width: 170px;">
            <option value=".">Пустой слот (.)</option>
            {#each beesGrouped() as group}
              <optgroup label={group.rarity}>
                {#each group.items as b}
                  <option value={b.code}>{b.code} — {b.name}</option>
                {/each}
              </optgroup>
            {/each}
          </select>

          <label class="row" style="gap: 4px; cursor: pointer;">
            <input type="checkbox" bind:checked={brushGifted} />
            Gifted (*)
          </label>

          <select bind:value={brushMutation}>
            {#each MUTATIONS as m}
              <option value={m.code}>{m.label}</option>
            {/each}
          </select>

          <input
            type="number"
            min="1"
            max="25"
            bind:value={brushLevel}
            placeholder="Ур."
            style="width: 68px;"
          />
        </div>
      </div>

      <div class="card">
        <h2>2. Целевые пчёлы (минимум в итоговом улье)</h2>
        <div class="row">
          <select bind:value={desiredBeeCode} style="min-width: 170px;">
            {#each beesGrouped() as group}
              <optgroup label={group.rarity}>
                {#each group.items as b}
                  <option value={b.code}>{b.code} — {b.name}</option>
                {/each}
              </optgroup>
            {/each}
          </select>
          <label class="row" style="gap: 4px; cursor: pointer;">
            <input type="checkbox" bind:checked={desiredBeeGifted} />
            Gifted (*)
          </label>
          <input
            type="number"
            min="1"
            max="50"
            bind:value={desiredBeeCount}
            style="width: 68px;"
          />
          <button onclick={addDesiredBee}>+ Добавить</button>
        </div>
        {#if desiredBees.length > 0}
          <div class="row" style="margin-top: 8px;">
            {#each desiredBees as d, i}
              <button onclick={() => removeDesiredBee(i)}>
                {d.bee}{d.gifted ? '*' : ''} ×{d.min_count} ✕
              </button>
            {/each}
          </div>
        {:else}
          <div class="muted" style="margin-top: 6px;">
            Пчёлы из комбо автоматически учитываются в этом минимуме.
          </div>
        {/if}
      </div>

      <div class="card">
        <h2>3. Целевые комбо ({meta?.combos.length ?? 0} в каталоге)</h2>
        <div class="combo-list">
          {#each meta?.combos ?? [] as c}
            <label class={selectedCombos.has(c.id) ? 'combo-item selected' : 'combo-item'}>
              <input
                type="checkbox"
                checked={selectedCombos.has(c.id)}
                onchange={() => toggleCombo(c.id)}
              />
              <div>
                <div><strong>{c.name}</strong></div>
                <div class="combo-meta">{comboSummary(c)}</div>
                {#if c.bonus}
                  <div class="combo-meta" style="color: #8fd3ff;">{c.bonus}</div>
                {/if}
              </div>
            </label>
          {/each}
        </div>
      </div>

      <div class="card">
        <h2>4. Бюджет Slot-Swapper и тикетов</h2>
        <div class="row">
          <label>
            <div class="muted">Бесплатных свапперов</div>
            <input type="number" min="0" bind:value={freeSwappers} style="width: 110px;" />
          </label>
          <label>
            <div class="muted">Куплено в магазине</div>
            <input type="number" min="0" bind:value={shopBought} style="width: 110px;" />
          </label>
          <label>
            <div class="muted">1 тикет = млрд мёда (B)</div>
            <input
              type="number"
              min="0"
              step="0.5"
              bind:value={ticketEquivB}
              style="width: 130px;"
            />
          </label>
        </div>
      </div>

      {#if solveResult}
        <div class="card">
          <h2>5. Оптимальный план (VERIFIED)</h2>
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
              <div class="v">{fmtHoney(solveResult.cost.total_honey_equiv)}</div>
            </div>
            <div class="stat">
              <div class="k">Узлов</div>
              <div class="v">{solveResult.nodes_explored}</div>
            </div>
          </div>

          {#if solveResult.remaining_removals.length > 0}
            <div class="muted" style="margin-bottom: 8px; color: #ffb36b;">
              Остались слоты под удаление/замену: {solveResult.remaining_removals.join(', ')}
            </div>
          {/if}

          <div class="row" style="margin-bottom: 8px;">
            <button disabled={stepIndex < 0} onclick={() => (stepIndex = -1)}>
              ◀ Исходный
            </button>
            <button
              disabled={stepIndex < 0}
              onclick={() => (stepIndex = Math.max(-1, stepIndex - 1))}
            >
              ←
            </button>
            <span class="muted">
              Шаг {stepIndex + 1} / {solveResult.actions.length}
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
              Финал ▶
            </button>
          </div>

          <div class="steps">
            {#if solveResult.actions.length === 0}
              <div class="step-row">Уже выполнено — 0 действий!</div>
            {:else}
              {#each solveResult.actions as act, i}
                <!-- svelte-ignore a11y_click_events_have_key_events -->
                <!-- svelte-ignore a11y_no_static_element_interactions -->
                <div
                  class={i === stepIndex ? 'step-row active' : 'step-row'}
                  onclick={() => (stepIndex = i)}
                >
                  <span>{i + 1}. {act.dsl}</span>
                  <span class="muted">{act.kind}</span>
                </div>
              {/each}
            {/if}
          </div>

          <div style="margin-top: 10px;">
            <div class="row" style="justify-content: space-between; margin-bottom: 4px;">
              <span class="muted">Компактный DSL для нейросети</span>
              <button onclick={() => copyText(solveResult!.dsl, 'DSL плана')}>
                Копировать для LLM
              </button>
            </div>
            <textarea rows="6" readonly value={solveResult.dsl}></textarea>
          </div>
        </div>
      {/if}

      <div class="card">
        <h2>DSL улья (H1) — импорт / экспорт для LLM</h2>
        <textarea rows="3" bind:value={hiveDslInput}></textarea>
        <div class="row" style="margin-top: 8px;">
          <button onclick={applyHiveDsl}>Применить в сетку</button>
          <button onclick={() => copyText(encodeHive(grid), 'H1 улья')}>
            Копировать H1
          </button>
        </div>
      </div>
    </div>
  </div>
</div>