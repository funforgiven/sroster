import type { GrantPermission } from "./grant-permissions";
import type { BaseEquipmentStats, EquipmentRanges, EquipmentRolls } from "./equipment-stats";

export interface Session {
  user: {
    name: string;
    friend_code: string;
    pin_configured: boolean;
    locked: boolean;
  } | null;
  csrf_token: string | null;
  cache_scope?: string | null;
  item_art?: boolean;
  native_asset_discovery?: boolean;
}

export type Measurement =
  number | string | boolean | null | string[] | Record<string, number> | Record<string, string> | Item[] | AlchemyQueueRow[]
  | ProfileBackups | Premium | Ping | PingAverage | Vip | GuildDonationFrame | GuildInviteFrame | TradeLoop | TradeTransportChoice[];
export type TradeLoop = { runs: number; revision: string };
export type TradeTransportChoice = { model: number; name: string };
export type GuildDonationFrame = { guild: string; revision: string; available_sp: number };
export type GuildInviteChoice = { player: string; expected_revision: string };
export type GuildInviteFrame = { guild: string; choices: GuildInviteChoice[] };
export type Ping = { ms: number; source: "game_host_icmp" };
export type PingAverage = Ping & { samples: number; observed_at: number };
export type Premium = {
  model: number;
  name: string | null;
  observed_at: number;
  period_ends_at: number | null;
  quota_seconds: number;
  paused: boolean;
};
export type Vip = {
  observed_at: number;
  period_ends_at: number | null;
  source: "isro_login_unix";
};
export interface ProfileBackups {
  revision: string;
  choices: { id: string; profile: string; date: string }[];
}
export interface AlchemyQueueRow {
  slot: number;
  name: string;
  target: number;
  ready: boolean;
}
export interface Item {
  slot: number;
  name: string;
  model?: number;
  code?: string;
  quantity?: number;
  plus?: number;
  durability?: number;
  expires_at?: number;
  avatar_kind?: "hat" | "dress" | "attachment" | "flag" | "spirit";
  facts?: ItemFacts;
  stat_rolls?: EquipmentRolls;
  stat_values?: EquipmentRanges;
  blue_options?: number;
  blue_attributes?: BlueAttribute[];
}
export type InventoryCount = { slots: number[]; quantity_total: string; unknown_quantity_places: number };
export type EquipmentRequirements = {
  race?: "chinese" | "european";
  gender?: "female" | "male";
  level?: number;
  masteries?: { id: number; name: string; level: number }[];
};
export type ItemFacts = {
  level?: number; max_stack?: number; cash_item?: boolean; rare?: boolean; seal_grade?: string;
  degree?: number; requirements?: EquipmentRequirements; base_stats?: BaseEquipmentStats;
};
export type BlueAttribute = { id: number; label: string };
export type PickRuleSource = "personal" | "unconfirmed" | "locale_shared";
export type SessionEvents = {
  started_at: number;
  deaths: number;
  drops: number;
  rare_drops: number;
};
export interface Character {
  id: number;
  name: string;
  server: string;
  level: number;
  received_at: number;
  reported_at?: number;
  overview_since?: number;
  previous_snapshot_at?: number;
  position_motion?: string;
  region?: number;
  online: boolean;
  publisher_fresh?: boolean;
  game_disconnected_at?: number | null;
  access?: CharacterDetails["access"];
  permissions?: GrantPermission[];
  profile_backups?: ProfileBackups;
  hp?: number;
  hp_max?: number;
  camp?: string;
  role?: string;
  xp_rate?: number;
  gold_per_loop?: number | null;
  native_sp?: { per_minute?: number; per_hour?: number; gained?: number } | null;
  free_slots?: number | null;
  weapon?: string | null;
  shield?: string | null;
  durability?: number | null;
  buffs?: string[] | null;
  bank_gold?: number | null;
  potions?: Record<string, number> | null;
  scrolls?: number | null;
  inventory?: Item[];
  trace_targets?: string[];
  trace_targets_source?: "nearby" | "spawns" | "party";
  trace_targets_live?: boolean;
  job_suit_live?: boolean;
  reverse_controls_live?: boolean;
  reverse_scrolls?: number;
  reverse_busy?: boolean;
  reverse_party_targets?: string[];
  reverse_places?: string[];
  session_events?: SessionEvents;
  job_goods?: { pouch_units?: number; transport_units?: number };
  trade_loop?: TradeLoop;
  trade_loop_edit?: boolean;
  trade_transport_choices?: TradeTransportChoice[];
  premium?: Premium;
  vip?: Vip;
  ping?: Ping;
  ping_average?: PingAverage;
  guild_donation?: GuildDonationFrame;
  guild_can_invite?: boolean;
  guild_invite?: GuildInviteFrame;
  alchemy_plus_items?: Record<string, string>;
  alchemy_queue?: AlchemyQueueRow[];
  [field: string]: Measurement | undefined;
}
export interface Party {
  now: number;
  access_revision?: string;
  online: number;
  mean_rate: number | null;
  members: Character[];
  training?: { areas: string[]; nearby_monsters: string[] };
}
export interface CharacterDetails {
  character: Character;
  access: "owner" | "play" | "read";
}

export class ApiError extends Error {
  readonly status: number;

  constructor(status: number, message: string) {
    super(message);
    this.status = status;
  }
}
// A transient refresh failure can leave a usable snapshot in the current query.
// A rejected request (including a revoked grant or replaced session) cannot.
export function rejectsCachedData(error: unknown) {
  return error instanceof ApiError && error.status < 500 && error.status !== 408 && error.status !== 429;
}

export function readableQueryData<T>({ data, error }: { data: T | undefined; error: unknown }) {
  return rejectsCachedData(error) ? undefined : data;
}

type ApiOptions = RequestInit & { cacheScope?: string | null };

export async function apiResponse(
  url: string,
  { cacheScope, ...options }: ApiOptions = {},
): Promise<Response> {
  if (cacheScope) {
    const headers = new Headers(options.headers);
    headers.set("X-Sroster-Cache-Scope", cacheScope);
    options.headers = headers;
  }
  let response: Response;
  try {
    response = await fetch(url, {
      credentials: "same-origin",
      cache: "no-store",
      ...options,
    });
  } catch (error) {
    if (options.signal?.aborted) throw error;
    throw new Error("Could not connect to Sroster.", { cause: error });
  }
  if (!response.ok) {
    const body = await response.json().catch(() => null);
    throw new ApiError(
      response.status,
      typeof body?.error === "string" ? body.error : `Request failed (${response.status}).`,
    );
  }
  return response;
}

export async function api<T>(url: string, options: ApiOptions = {}): Promise<T> {
  const response = await apiResponse(url, options);
  if (response.status === 204) return undefined as T;
  try {
    return await response.json();
  } catch (error) {
    if (options.signal?.aborted) throw error;
    throw new Error("The server response could not be read.", { cause: error });
  }
}
export function sessionSocketUrl(path: string, base: string, scope: string | null) {
  const url = new URL(path, base);
  url.protocol = url.protocol === "https:" ? "wss:" : "ws:";
  if (scope !== null) url.searchParams.set("cache_scope", scope);
  return url;
}
export function post<T>(url: string, csrf: string, data: unknown = {}, options: Pick<ApiOptions, "signal" | "cacheScope"> = {}) {
  return api<T>(url, {
    ...options,
    method: "POST",
    headers: { "Content-Type": "application/json", "X-CSRF-Token": csrf },
    body: JSON.stringify(data),
  });
}
