import { nativeNameMatcher, type NativeSearchLocale } from "./native-labels.ts";

type ShopItem = { page: number; slot: number; model: number; name: string };
type Shop = { model: number; name: string; items: ShopItem[] };
export type TownShops = { shops: Shop[]; limited: boolean };
type Status = "unavailable" | "merchantUnavailable" | "empty" | "noMatch" | "ready";

export function filterTownGoods(stock: TownShops | null | undefined, merchant: number | null,
  search: string, searchLocale?: NativeSearchLocale) {
  const shops = stock?.shops ?? [];
  const selected = merchant === null ? shops : shops.filter((shop) => shop.model === merchant);
  const merchantMissing = merchant !== null && selected.length === 0;
  const term = search.trim();
  const matchesName = nativeNameMatcher(term, searchLocale);
  const goods = selected.flatMap((shop) => shop.items.map((item) => ({ shop, item })));
  const rows = goods.filter(({ item }) => matchesName(item.name) || String(item.model).includes(term));
  const status: Status = !stock ? "unavailable" : merchantMissing ? "merchantUnavailable"
    : goods.length === 0 ? "empty" : rows.length === 0 ? "noMatch" : "ready";
  return { merchantMissing, status, rows };
}
