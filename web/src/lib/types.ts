export type Rarity = 'Common' | 'Rare' | 'Epic' | 'Legendary' | 'Mythic' | 'Event';

export interface BeeMeta {
  code: string;
  name: string;
  rarity: Rarity;
  color: 'Colorless' | 'Red' | 'Blue';
  expected_rj: number | null;
  expected_rj_gifted: number | null;
}

export interface ComboCellMeta {
  q: number;
  r: number;
  bee: string;
  gifted: boolean;
  mutation: string | null;
}

export interface ComboMeta {
  id: string;
  name: string;
  tags: string[];
  bonus: string;
  reward: string;
  cells: ComboCellMeta[];
}

export interface MetaResponse {
  ok: boolean;
  stagger: string;
  economy: {
    rj_honey_cost: number;
    ticket_honey_equiv: number;
    swapper_shop: {
      initial_ticket_cost: number;
      step_ticket_cost: number;
      max_ticket_cost: number;
    };
  };
  bees: BeeMeta[];
  combos: ComboMeta[];
  combos_checked_date: string;
}

export interface BeeSlot {
  bee: string;
  gifted: boolean;
  mutation: string | null;
  level: number | null;
}

export interface DesiredBeeInput {
  bee: string;
  gifted: boolean;
  min_count: number;
}

export interface RemoveBeeInput {
  bee: string;
  count: number;
}

export interface PlacedCombo {
  id: string;
  name: string;
  bonus?: string;
  slots: string[];
}

export interface RemovedBeeDto {
  slot: string;
  bee: string;
  gifted: boolean;
  mutation: string | null;
}

export interface MutationTodoDto {
  slot: string;
  bee: string;
  mutation: string;
  mutation_name: string;
}

export interface ActionDto {
  dsl: string;
  kind: 'swap' | 'roll' | 'mutate' | 'lock';
  a?: string;
  b?: string;
  slot?: string;
  target?: string;
  gifted?: boolean;
  expected_rj?: number | null;
  mutation?: string;
}

export interface SolveResponse {
  ok: boolean;
  verified: boolean;
  timed_out?: boolean;
  elapsed_ns?: number;
  elapsed_label?: string;
  cost: {
    swaps_used: number;
    swapper_tickets: number;
    expected_rj: number;
    expected_rj_honey: number;
    total_honey_equiv: number;
    mutations_needed: number;
  };
  nodes_explored: number;
  placements: PlacedCombo[];
  removed_by_type?: RemovedBeeDto[];
  mutations_needed_list?: MutationTodoDto[];
  initial_matches?: PlacedCombo[];
  step_matches?: PlacedCombo[][];
  final_matches?: PlacedCombo[];
  actions: ActionDto[];
  remaining_removals: string[];
  step_hives: string[];
  after_hive: string;
  dsl: string;
  error?: string;
}

export interface ScanResponse {
  ok: boolean;
  matches: PlacedCombo[];
  error?: string;
}

export type AdviceVerdict = 'active' | 'ideal' | 'safe' | 'moderate' | 'risky' | 'critical';

export interface LostBeeDto {
  slot: string;
  bee: string;
  gifted: boolean;
  mutation: string | null;
  level: number | null;
  target_bee: string;
  target_gifted: boolean;
  total_in_hive: number;
  gifted_in_hive: number;
  is_event: boolean;
  is_unique_gifted: boolean;
  is_unique_species: boolean;
  is_duplicate: boolean;
  can_swap_from_hive: boolean;
}

export interface ComboAdviceOptionDto {
  slots: string[];
  score: number;
  verdict: AdviceVerdict;
  exact_matches: number;
  mutate_only: number;
  cells_to_change: number;
  swappable_count: number;
  lost_bees: LostBeeDto[];
}

export interface AdviseResponse {
  ok: boolean;
  combo_id: string;
  combo_name: string;
  combo_bonus: string;
  options: ComboAdviceOptionDto[];
  error?: string;
}

export type PriorityMode = 'save_swappers' | 'balanced' | 'save_honey';

export interface SavedBuild {
  id: string;
  name: string;
  updatedAt: string;
  beeCount?: number;
  giftedCount?: number;
  hiveDsl: string;
  locked: string[];
  replaceable: string[];
  mustRemove: string[];
  desiredBees: DesiredBeeInput[];
  removeBees?: RemoveBeeInput[];
  selectedCombos: string[];
  availableSwappers: number;
  priorityMode: PriorityMode;
  preserveExisting: boolean;
}