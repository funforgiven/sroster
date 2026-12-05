import type { PickRuleSource } from "./api";
import { useLiveCatalogMarker, type SavedItemRuleCatalog } from "./live-views.ts";

type Catalog = SavedItemRuleCatalog | "pick_rules";

const pageKeys = {
  town_buy: ["town-buy"],
  trade_items: ["trade-items"],
  stall_rules: ["stall-rules"],
  pick_rules: ["pick-rules", "pick-rules-ez"],
} as const satisfies Record<Catalog, readonly string[]>;

type Status = "waiting" | "ready" | "unavailable";
type Marker = { status: Status; revision: string | null; fresh: boolean; editable: boolean;
  ez_status?: Status; source?: PickRuleSource | null; search_locale?: "tr" | null };

type RulePage = Pick<Marker, "status" | "revision" | "source" | "search_locale">;

export function matchesRuleMarker(catalog: Catalog, page: RulePage, marker: Marker | undefined,
  ez: boolean, requireRevision: boolean) {
  if (!marker) return false;
  const status = ez ? marker.ez_status : marker.status;
  const revision = ez && status !== "ready" ? null : marker.revision;
  return page.status === status && (!requireRevision || page.revision === revision)
    && (ez || (page.search_locale ?? null) === (marker.search_locale ?? null))
    && (catalog !== "pick_rules" || page.source === marker.source);
}

export function useSavedItemRules(catalog: Catalog, id: string, enabled = true) {
  const character = Number(id);
  const view = catalog === "pick_rules" ? { topic: "pick_rule_catalog", character } as const
    : { topic: "saved_item_rules", character, catalog } as const;
  const { live, marker } = useLiveCatalogMarker<Marker>(view, id, catalog, pageKeys[catalog], enabled);

  return {
    live,
    readable(page: RulePage, ez = false) {
      return !live || matchesRuleMarker(catalog, page, marker, ez, false);
    },
    matches(page: RulePage, ez = false) {
      return !live || matchesRuleMarker(catalog, page, marker, ez, true);
    },
    editable: !live || marker?.editable === true,
  };
}
