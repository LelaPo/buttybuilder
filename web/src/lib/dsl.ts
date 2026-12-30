import type { BeeSlot } from './types';

export const HIVE_COLS = 5;
export const HIVE_ROWS = 10;

export function slotKey(col: number, row: number): string {
  return `c${col + 1}r${row + 1}`;
}

export function parseSlotKey(key: string): { col: number; row: number } | null {
  const m = /^c([1-5])r([1-9]|10)$/.exec(key.trim());
  if (!m) return null;
  return { col: Number(m[1]) - 1, row: Number(m[2]) - 1 };
}

export function encodeToken(bs: BeeSlot | null): string {
  if (!bs) return '.';
  let out = bs.bee;
  if (bs.gifted) out += '*';
  if (bs.mutation) out += `#${bs.mutation}`;
  if (bs.level != null) out += `@${bs.level}`;
  return out;
}

export function decodeToken(tok: string): BeeSlot | null {
  const t = tok.trim();
  if (!t || t === '.') return null;
  let rest = t;
  let level: number | null = null;
  const atIdx = rest.indexOf('@');
  if (atIdx !== -1) {
    level = Number(rest.slice(atIdx + 1));
    if (!Number.isFinite(level)) throw new Error(`Invalid level in '${tok}'`);
    rest = rest.slice(0, atIdx);
  }
  let mutation: string | null = null;
  const hashIdx = rest.indexOf('#');
  if (hashIdx !== -1) {
    mutation = rest.slice(hashIdx + 1);
    rest = rest.slice(0, hashIdx);
  }
  let gifted = false;
  if (rest.endsWith('*')) {
    gifted = true;
    rest = rest.slice(0, -1);
  }
  if (!rest) throw new Error(`Missing bee code in '${tok}'`);
  return { bee: rest, gifted, mutation, level };
}

export function encodeHive(grid: (BeeSlot | null)[][]): string {
  const rows: string[] = [];
  for (let row = HIVE_ROWS - 1; row >= 0; row--) {
    const cols: string[] = [];
    for (let col = 0; col < HIVE_COLS; col++) {
      cols.push(encodeToken(grid[row][col]));
    }
    rows.push(cols.join(','));
  }
  return `H1:${rows.join('/')}`;
}

export function decodeHive(dsl: string): (BeeSlot | null)[][] {
  const trimmed = dsl.trim();
  if (!trimmed.startsWith('H1:')) throw new Error('Строка должна начинаться с H1:');
  const rowStrs = trimmed.slice(3).split('/');
  if (rowStrs.length !== HIVE_ROWS) {
    throw new Error(`Ожидалось ${HIVE_ROWS} рядов, получено ${rowStrs.length}`);
  }
  const grid: (BeeSlot | null)[][] = Array.from({ length: HIVE_ROWS }, () =>
    Array.from({ length: HIVE_COLS }, () => null)
  );
  for (let i = 0; i < HIVE_ROWS; i++) {
    const row = HIVE_ROWS - 1 - i;
    const cols = rowStrs[i].split(',');
    if (cols.length !== HIVE_COLS) {
      throw new Error(`Ряд ${row + 1}: ожидалось ${HIVE_COLS} колонок, получено ${cols.length}`);
    }
    for (let col = 0; col < HIVE_COLS; col++) {
      grid[row][col] = decodeToken(cols[col]);
    }
  }
  return grid;
}

export function sampleBlueHiveDsl(): string {
  return 'H1:TD*,BY*,TD*,BY*,BY*/BY*,BY*,BY*,BY*,BY*/BY*,BY*,MU*,BY*,BY*/BY*,BE*,SH*,BY*,TB*/BY*,BY*,BB*,ST*,BY*/BY*,BY*,BY*,BY*,BY*/BY*,BY*,BY*,BY*,BY*/BY*,BY*,BY*,BY*,BY*/BR,BR,BR,BR,BR/BR,BR,BR,BR,BR';
}