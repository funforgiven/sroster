import { useEffect, useRef } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";

import type { PickRuleSource } from "./api";
import { useLiveView, type SavedItemRuleCatalog } from "./live-views";

type Catalog = SavedItemRuleCatalog | "pick_rules";

const pageKeys = {
  town_buy: ["town-buy"],
  trade_items: ["trade-items"],
  stall_rules: ["stall-rules"],
  pick_rules: ["pick-rules", "pick-rules-ez"],
} as const satisfies Record<Catalog, readonly string[]>;

type Status = "waiting" | "ready" | "unavailable";
type Marker = { status: Status; revision: string | null; fresh: boolean; editable: boolean;
  ez_status?: Status; source?: PickRuleSource | null };

export function useSavedItemRules(catalog: Catalog, id: string, enabled = true) {
  const client = useQueryClient();
  const headKey = ["saved-item-rules", id, catalog];
  const character = Number(id);
  const view = catalog === "pick_rules" ? { topic: "pick_rule_catalog", character } as const
    : { topic: "saved_item_rules", character, catalog } as const;
  const live = useLiveView(view, headKey, enabled);
  const marker = useQuery<Marker>({ queryKey: headKey, meta: { characterAccess: true }, enabled: false }).data;
  const wasLive = useRef(false);

  useEffect(() => {
    const refresh = enabled && (live || wasLive.current);
    wasLive.current = live;
    if (!refresh) return;
    const keys: readonly string[] = pageKeys[catalog];
    const pages = { predicate: ({ queryKey }: { queryKey: readonly unknown[] }) =>
      typeof queryKey[0] === "string" && keys.includes(queryKey[0]) && queryKey[1] === id };
    if (live && !marker) {
      void client.resetQueries(pages);
      return;
    }
    let current = true;
    void client.cancelQueries(pages).then(() => {
      if (current) void client.invalidateQueries(pages);
    });
    return () => { current = false; };
  }, [catalog, client, enabled, id, live, marker]);

  return {
    live,
    matches(page: Pick<Marker, "status" | "revision" | "source">, ez = false) {
      if (!live) return true;
      if (!marker) return false;
      const status = ez ? marker.ez_status : marker.status;
      const revision = ez && status !== "ready" ? null : marker.revision;
      return page.status === status && page.revision === revision
        && (catalog !== "pick_rules" || page.source === marker.source);
    },
    editable: !live || marker?.editable === true,
  };
}
