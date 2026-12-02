import { useEffect, useRef } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";

import { useLiveView, type SavedItemRuleCatalog } from "./live-views";

const pageKeys = {
  town_buy: "town-buy",
  trade_items: "trade-items",
  stall_rules: "stall-rules",
} as const satisfies Record<SavedItemRuleCatalog, string>;

type Marker = { status: "waiting" | "ready" | "unavailable"; revision: string | null; fresh: boolean; editable: boolean };

export function useSavedItemRules(catalog: SavedItemRuleCatalog, id: string) {
  const client = useQueryClient();
  const headKey = ["saved-item-rules", id, catalog];
  const live = useLiveView({ topic: "saved_item_rules", character: Number(id), catalog }, headKey, true);
  const marker = useQuery<Marker>({ queryKey: headKey, meta: { characterAccess: true }, enabled: false }).data;
  const wasLive = useRef(false);

  useEffect(() => {
    const refresh = live || wasLive.current;
    wasLive.current = live;
    if (!refresh) return;
    const pages = { queryKey: [pageKeys[catalog], id] };
    if (live && !marker) {
      void client.resetQueries(pages);
      return;
    }
    let current = true;
    void client.cancelQueries(pages).then(() => {
      if (current) void client.invalidateQueries(pages);
    });
    return () => { current = false; };
  }, [catalog, client, id, live, marker]);

  return {
    live,
    matches: (page: Pick<Marker, "status" | "revision">) => !live
      || (marker !== undefined && marker.revision === page.revision && marker.status === page.status),
    editable: !live || marker?.editable === true,
  };
}
