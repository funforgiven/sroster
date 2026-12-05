import { createContext, useContext, useEffect, useRef, useState } from "react";
import { useQuery, useQueryClient, type QueryKey } from "@tanstack/react-query";

export type AlchemyRange = "24h" | "7d" | "30d";
export type StatisticsPeriod = "6h" | "24h" | "7d" | "30d";
export type StallInventoryFilter = {
  q: string;
  sort: "slot" | "name" | "quantity" | "stall" | "consignment" | "stall_price" | "consignment_price";
  descending: boolean;
};
export type GoldHistoryFilter = {
  timezone: string;
  days: number;
  start: string;
  basis: "selected" | "carried" | "adjusted";
  character: number | null;
  group: string | null;
};
export type ProfileSettingsPanel = "protection" | "attack" | "town" | "pick_filter" | "party" | "training" | "trace"
  | "auto_configure" | "bot_notifications" | "pet" | "quest_options" | "trade_options" | "stall_options" | "exchange"
  | "academy" | "guild";
export type SavedItemRuleCatalog = "town_buy" | "trade_items" | "stall_rules";
export type SchedulePreviewDraft = {
  scope: "all_owned" | "character";
  character: number | null;
  target_binding: string | null;
  action: string;
  time: string;
  days: readonly number[];
  timezone: string;
  enabled: boolean;
};

type View = { topic: "admissions" | "admission_review_count" | "installations" | "alert_inbox" | "reminder_inbox"
  | "alert_settings" | "alert_groups" | "alert_quiet_hours" | "roster_organization" | "roster_summary_preferences" | "roster_columns" | "appearance"
  | "schedule_list" | "grants_given" | "grants_received" | "history_marks" | "note_characters" | "character_choices" | "gold_preferences"
  | "chat_preferences" | "browser_sessions" | "training_summary" | "town_returns" | "overlay_preview" | "overlay_settings" | "map_preferences" | "expiry_warning_preferences" }
  | { topic: "command_receipts"; ids: readonly string[] }
  | { topic: "layout_settings"; surface: "overview" | "roster" }
  | { topic: "layout_publication_preview"; surface: "overview" | "roster"; source: string; device: "computer" | "phone" }
  | { topic: "schedule_run"; schedule: string }
  | { topic: "schedule_preview"; draft: SchedulePreviewDraft }
  | { topic: "note_detail"; note: string }
  | { topic: "note_list"; filter: { q: string; done: boolean | null; character: string | null; offset: number } }
  | { topic: "gold_history"; filter: GoldHistoryFilter }
  | { topic: "gold_today"; character: number | null; timezone: string }
  | { topic: "console_uniques" | "history_head" | "death_history_head"; character: number | null }
  | { topic: "guild_storage"; character: number | null; same_guild: boolean }
  | ({ character: number } & (
  | { topic: "containers"; carried_and_worn: boolean; include_counts?: boolean }
  | { topic: "item_card"; source: string; index: number }
  | { topic: "overview"; live: boolean }
  | { topic: "statistics_today"; timezone: string }
  | { topic: "statistics_history"; selection: { kind: "range"; range: StatisticsPeriod } | { kind: "mark"; mark: string } }
  | { topic: "map_events"; filter: { hours: number; deaths: boolean; rares: boolean; equipment: boolean } }
  | { topic: "training_area_map"; selection: { profile: string; area: string } }
  | { topic: "profile_settings"; panel: ProfileSettingsPanel }
  | { topic: "saved_item_rules"; catalog: SavedItemRuleCatalog }
  | { topic: "pick_rule_catalog" | "quest_catalog" }
  | { topic: "route_library" | "picture_links" | "public_links" }
  | { topic: "route_calculation"; request: string }
  | { topic: "stall_inventory"; filter: StallInventoryFilter }
  | { topic: "character" | "social" | "nearby" | "chat_outgoing" | "alchemy_summary" | "consignment" | "stall_stock" | "stall_sales" | "pets" | "party_roster" | "taxi" | "guild_roster" | "academy" | "active_quests" | "masteries" | "town_shops" | "nearby_players" | "recent_events" | "combat" }
  | { topic: "radar"; group: string }
  | { topic: "commands"; receipt: string | null }
  | { topic: "alchemy_history"; range: AlchemyRange }
));

const legacyTopics = ["containers", "overview", "social", "nearby", "radar", "commands", "chat_outgoing"];

function identity(view: View): string {
  if (view.topic === "command_receipts") return JSON.stringify([view.topic, view.ids.map((id) => id.toLowerCase())]);
  if (view.topic === "layout_settings") return JSON.stringify([view.topic, view.surface]);
  if (view.topic === "layout_publication_preview") return JSON.stringify([view.topic, view.surface, view.source.toLowerCase(), view.device]);
  if (view.topic === "item_card") return JSON.stringify([view.topic, view.character, view.source, view.index]);
  if (view.topic === "route_calculation") return JSON.stringify([view.topic, view.character, view.request.toLowerCase()]);
  if (view.topic === "schedule_preview") {
    const { scope, character, target_binding, action, time, days, timezone, enabled } = view.draft;
    return JSON.stringify([view.topic, scope, character, target_binding, action, time, days, timezone, enabled]);
  }
  if (view.topic === "note_list") {
    const { q, done, character, offset } = view.filter;
    return JSON.stringify([view.topic, q, done, character, offset]);
  }
  if (view.topic === "note_detail") return JSON.stringify([view.topic, view.note.toLowerCase()]);
  if (view.topic === "gold_history") {
    const { timezone, days, start, basis, character, group } = view.filter;
    return JSON.stringify([view.topic, timezone, days, start, basis, character, group?.toLowerCase()]);
  }
  if (view.topic === "gold_today") return JSON.stringify([view.topic, view.character, view.timezone]);
  if (view.topic === "statistics_today") {
    return JSON.stringify([view.topic, view.character, view.timezone]);
  }
  if (view.topic === "statistics_history") {
    const { selection } = view;
    return JSON.stringify([view.topic, view.character, selection.kind,
      selection.kind === "mark" ? selection.mark.toLowerCase() : selection.range]);
  }
  if (view.topic === "training_area_map") {
    return JSON.stringify([view.topic, view.character, view.selection.profile, view.selection.area]);
  }
  if (view.topic === "profile_settings") {
    return JSON.stringify([view.topic, view.character, view.panel]);
  }
  if (view.topic === "saved_item_rules") {
    return JSON.stringify([view.topic, view.character, view.catalog]);
  }
  if (view.topic === "containers") {
    return JSON.stringify([view.topic, view.character, view.carried_and_worn, view.include_counts === true]);
  }
  return [view.topic, "character" in view ? view.character : null,
    view.topic === "overview" ? view.live
      : view.topic === "radar" ? view.group.toLowerCase()
        : view.topic === "commands" ? view.receipt?.toLowerCase()
          : view.topic === "alchemy_history" ? view.range
            : view.topic === "schedule_run" ? view.schedule.toLowerCase()
              : view.topic === "map_events" ? [view.filter.hours, view.filter.deaths, view.filter.rares, view.filter.equipment].join(",")
                : view.topic === "guild_storage" ? view.same_guild
                  : view.topic === "stall_inventory" ? JSON.stringify([view.filter.q, view.filter.sort, view.filter.descending])
                    : ""].join(":");
}

// Effects for all the panels on a page can mount or unmount in the same turn.
// Send only the final list, relative to the last request on this connection.
export function batchViewRequests(send: (message: string) => void, visible: boolean) {
  let requested: readonly View[] = [];
  let queued = false;
  let last: string | undefined;
  function schedule() {
    if (queued) return;
    queued = true;
    queueMicrotask(() => {
      queued = false;
      const message = JSON.stringify({ type: "subscribe", views: visible ? requested : [] });
      if (message !== last) {
        last = message;
        send(message);
      }
    });
  }
  return {
    update(views: readonly View[]) { requested = views; schedule(); },
    setVisible(next: boolean) { visible = next; schedule(); },
  };
}

type ViewListener = (data: unknown, connected: boolean) => void;
type Subscription = { view: View; listeners: Set<ViewListener>; latest?: { data: unknown } };

export class LiveViews {
  private subscriptions = new Map<string, Subscription>();
  private accessListeners = new Set<() => void>();
  private topics = new Set(legacyTopics);
  private send?: (views: View[]) => void;

  private publish() {
    this.send?.(Array.from(this.subscriptions.values(), ({ view }) => view)
      .filter(({ topic }) => this.topics.has(topic)).slice(0, 12));
  }

  add(view: View, listener: ViewListener) {
    const key = identity(view);
    const existing = this.subscriptions.get(key);
    const record: Subscription = existing ?? { view, listeners: new Set() };
    record.listeners.add(listener);
    if (!existing) {
      this.subscriptions.set(key, record);
      this.publish();
    } else if (record.latest) {
      listener(record.latest.data, true);
    }
    return () => {
      record.listeners.delete(listener);
      if (!record.listeners.size) {
        this.subscriptions.delete(key);
        this.publish();
      }
    };
  }

  connect(send: (views: View[]) => void, topics: readonly string[] = legacyTopics) {
    this.topics = new Set(topics);
    this.send = send;
    this.publish();
  }

  receive(view: View, data: unknown) {
    const record = this.subscriptions.get(identity(view));
    if (!record) return;
    record.latest = { data };
    for (const listener of record.listeners) listener(data, true);
  }

  onAccessChange(listener: () => void) {
    this.accessListeners.add(listener);
    return () => { this.accessListeners.delete(listener); };
  }

  resetAccess() {
    for (const record of this.subscriptions.values()) record.latest = undefined;
    for (const listener of this.accessListeners) listener();
  }

  disconnect() {
    this.send = undefined;
    for (const record of this.subscriptions.values()) {
      record.latest = undefined;
      for (const listener of record.listeners) listener(undefined, false);
    }
  }
}

export const LiveViewsContext = createContext<LiveViews | null>(null);

export function useLiveView(view: View, queryKey: QueryKey, enabled: boolean, { cacheNull = false } = {}) {
  const views = useContext(LiveViewsContext);
  const client = useQueryClient();
  const wire = JSON.stringify(view);
  const cache = JSON.stringify(queryKey);
  const key = wire + cache;
  const [ready, setReady] = useState<{ views: LiveViews; key: string } | null>(null);
  useEffect(() => {
    setReady(null);
    if (!views || !enabled) return;
    const target = JSON.parse(wire) as View;
    if ("character" in target && target.character !== null &&
        (!Number.isSafeInteger(target.character) || target.character <= 0)) return;
    const query = { queryKey: JSON.parse(cache) as QueryKey, exact: true };
    const connectedView = { views, key };
    return views.add(target, (data, connected) => {
      if (!connected) {
        setReady(null);
        void client.invalidateQueries(query);
      } else if (data === null && !cacheNull) {
        setReady(connectedView);
        void client.resetQueries(query);
      } else {
        const fetching = client.getQueryState(query.queryKey)?.fetchStatus;
        if (fetching === "fetching" || fetching === "paused") void client.cancelQueries(query);
        client.setQueryData(query.queryKey, data);
        setReady(connectedView);
      }
    });
  }, [cache, cacheNull, client, enabled, key, views, wire]);
  return enabled && ready?.views === views && ready?.key === key;
}

export function useLiveCatalogMarker<Marker>(view: View, id: string, name: string, pageKeys: readonly string[], enabled = true) {
  const client = useQueryClient();
  const queryKey = ["catalog-marker", id, name];
  const live = useLiveView(view, queryKey, enabled);
  const marker = useQuery<Marker>({ queryKey, meta: { characterAccess: true }, enabled: false }).data;
  const wasLive = useRef(false);

  useEffect(() => {
    const refresh = enabled && (live || wasLive.current);
    wasLive.current = live;
    if (!refresh) return;
    const pages = { predicate: ({ queryKey }: { queryKey: readonly unknown[] }) =>
      typeof queryKey[0] === "string" && pageKeys.includes(queryKey[0]) && queryKey[1] === id };
    if (live && !marker) {
      void client.resetQueries(pages);
      return;
    }
    let current = true;
    void client.cancelQueries(pages).then(() => {
      if (current) void client.invalidateQueries(pages, { cancelRefetch: false });
    });
    return () => { current = false; };
  }, [client, enabled, id, live, marker, pageKeys]);

  return { live, marker };
}
