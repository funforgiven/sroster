import { lazy, Suspense, useRef, useState, type ComponentProps } from "react";
import { Tabs } from "@base-ui/react/tabs";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  Archive, ArrowLeftRight, Backpack, Briefcase, Building2, Coins, LayoutGrid, List,
  PawPrint, Shield, ShoppingBag, Sparkles, Truck, type LucideIcon,
} from "lucide-react";
import { Button, buttonVariants } from "./components/ui/button";
import { api, ApiError, type Character, type Item } from "./lib/api";
import { inventoryCopy } from "./lib/inventory-copy";
import { useLiveView } from "./lib/live-views";
import { copyFor, useCopy, useLocale, type Locale } from "./lib/locale";
import { InventorySort } from "./inventory-sort";
import { InventoryPickRuleEditor } from "./inventory-pick-rule-editor";
import { EquipmentPaperdoll, FIRST_CARRIED_SLOT, ItemCountSummary, SlotGrid } from "./inventory-grid";
import { SavedProfileSettings } from "./profile-settings";
const InventoryTable = lazy(() => import("./item-table"));

const GuildStorage = lazy(() => import("./guild-storage"));

const numeric = new Intl.NumberFormat(undefined, { maximumFractionDigits: 1 });
export function display(value: unknown, locale?: Locale): string {
  if (value == null) return "—";
  if (typeof value === "number") return locale ? value.toLocaleString(locale, { maximumFractionDigits: 1 }) : numeric.format(value);
  if (typeof value === "boolean") return copyFor(inventoryCopy, locale ?? "en")(value ? "yes" : "no");
  const list = (values: string[]) => (locale ? new Intl.ListFormat(locale).format(values) : values.join(", ")) || "—";
  if (Array.isArray(value)) return list(value.map((entry) => display(entry, locale)));
  if (typeof value === "object")
    return (
      list(Object.entries(value).map(([key, entry]) => `${key} ${display(entry, locale)}`))
    );
  return String(value);
}
export function ItemTable(props: ComponentProps<typeof InventoryTable>) {
  const t = useCopy(inventoryCopy);
  const locale = useLocale();
  return (
    <Suspense fallback={<p role="status" lang={locale}>{t("loadingInventory")}</p>}>
      <InventoryTable {...props} />
    </Suspense>
  );
}

export function Inventory({ items }: { items?: Item[] | null }) {
  const t = useCopy(inventoryCopy);
  return (
    <section className="panel">
      <h2>{t("inventory")}</h2>
      {items?.length ? (
        <ItemTable items={items} />
      ) : (
        <p>{t(items ? "bagEmpty" : "bagUnavailable")}</p>
      )}
    </section>
  );
}

export const containerNames = {
  carried: "Carried bag",
  equipment: "Equipped items",
  avatar: "Avatar",
  job_equipment: "Job equipment",
  job_pouch: "Job pouch",
  pickup_pet: "Pickup pet",
  transport: "Transport",
  storage: "Personal storage",
  guild: "Guild storage",
};
type Kind = keyof typeof containerNames;
const inventoryTabs: Record<Kind, string> = {
  carried: "Inventory",
  equipment: "Equipment",
  avatar: "Avatar",
  job_equipment: "Job",
  job_pouch: "Job Pouch",
  pickup_pet: "Pet",
  transport: "Transport",
  storage: "Storage",
  guild: "Guild",
};
const inventoryTabIcons: Record<Kind, LucideIcon> = {
  carried: Backpack,
  equipment: Shield,
  avatar: Sparkles,
  job_equipment: Briefcase,
  job_pouch: ShoppingBag,
  pickup_pet: PawPrint,
  transport: Truck,
  storage: Archive,
  guild: Building2,
};
const inventoryKinds = Object.keys(inventoryTabs) as Kind[];
interface Snapshot {
  at: number;
  changed_at?: number;
  contents: { size: number; items: Item[] } | null;
}

export function useCharacterContainers(id: string, enabled = true, carriedAndWorn = false) {
  const queryKey = carriedAndWorn ? ["containers", id, "carried-and-worn"] : ["containers", id];
  const live = useLiveView({ topic: "containers", character: Number(id), carried_and_worn: carriedAndWorn }, queryKey, enabled);
  return useQuery({
    meta: { characterAccess: true },
    queryKey,
    queryFn: ({ signal }) => api<{ containers: Partial<Record<Kind, Snapshot>> }>(
      `/api/characters/${encodeURIComponent(id)}/containers${carriedAndWorn ? "?carried_and_worn=true" : ""}`,
      { signal },
    ),
    enabled,
    refetchInterval: live ? false : carriedAndWorn ? 2000 : 10000,
    refetchOnWindowFocus: !live,
    retry: false,
  });
}

function RefreshContainer({ id, kind }: { id: string; kind: Kind }) {
  const client = useQueryClient();
  const refresh = useMutation({
    mutationFn: async () => {
      const keys = [["containers", id]];
      if (kind === "carried") keys.push(["character", id]);
      if (kind === "guild") keys.push(["guild-storage", id]);
      await Promise.all(
        keys.map((queryKey) =>
          client.refetchQueries(
            { queryKey, exact: queryKey[0] !== "containers", type: "active" },
            { throwOnError: true },
          ),
        ),
      );
    },
  });
  return (
    <>
      <Button
        variant="outline"
        size="sm"
        onClick={() => refresh.mutate()}
        disabled={refresh.isPending}
      >
        {refresh.isPending ? "Refreshing…" : "Refresh"}
      </Button>
      {refresh.isSuccess && (
        <span role="status">
          Fetched the latest report for {containerNames[kind].toLowerCase()}.
        </span>
      )}
      {refresh.isError && <span role="alert">{refresh.error.message}</span>}
    </>
  );
}

export function CharacterInventory({
  id, character, csrf, canWrite, canEditExchange, canEditPickRules,
}: {
  id: string; character: Character; csrf: string; canWrite: boolean; canEditExchange: boolean; canEditPickRules: boolean;
}) {
  const t = useCopy(inventoryCopy);
  const locale = useLocale();
  const [kind, setKind] = useState<Kind | "exchange">("carried");
  const [viewMode, setViewMode] = useState<"grid" | "list">("grid");
  const [rule, setRule] = useState<{ kind: Kind; item: Item & { model: number } } | null>(null);
  const ruleTrigger = useRef<HTMLButtonElement>(null);
  const carried = kind === "carried";
  const query = useCharacterContainers(id, kind !== "exchange",
    character.online && (carried || kind === "equipment" || kind === "job_equipment"));
  const accessLost = query.error instanceof ApiError && [401, 403, 404].includes(query.error.status);
  const sample = kind === "exchange" ? undefined : query.data?.containers[kind];
  const liveBag = carried && !query.isError ? sample?.contents : null;
  const bag = liveBag?.items ?? character.inventory;
  const receivedAt = liveBag ? sample?.at ?? character.received_at : character.received_at;
  const canSort = canWrite && character.online && character.sort_controls === true;
  const avatar = kind === "avatar";
  const job = kind === "job_equipment";
  const items = carried ? bag : sample?.contents?.items;
  const ruleKind = kind === "carried" || kind === "pickup_pet" ? kind : null;
  const ruleItemPresent = rule !== null && rule.kind === kind && !(!carried && query.isError)
    && !!items?.some((item) => item.slot === rule.item.slot && item.model === rule.item.model && item.code === rule.item.code);
  const pickRulesHandler = ruleKind !== null && typeof character.pick_rules_revision === "string"
    ? (item: Item & { model: number }, origin: HTMLButtonElement) => {
      ruleTrigger.current = origin;
      setRule({ kind: ruleKind, item });
    } : undefined;
  const characterId = Number(id);
  const equipmentItems = query.data?.containers.equipment?.contents?.items;
  const jobItems = query.data?.containers.job_equipment?.contents?.items;
  const avatarItems = query.data?.containers.avatar?.contents?.items;
  const freeSlots = typeof character.free_slots === "number" ? character.free_slots : null;
  const bagCapacity = liveBag ? liveBag.size - FIRST_CARRIED_SLOT : carried && bag
    ? Math.max(96, bag.reduce((max, item) => Math.max(max, item.slot - FIRST_CARRIED_SLOT + 1), 0),
      freeSlots != null ? bag.length + freeSlots : 96)
    : sample?.contents?.size ?? 0;

  let content;
  if (query.isError && (!carried || accessLost)) {
    content = <p role="alert">{query.error.message}</p>;
  } else if (kind === "equipment" && viewMode === "grid") {
    content = items == null && query.isPending ? (
      <p role="status">Loading inventory…</p>
    ) : items == null && sample ? (
      <p>This container is unavailable in phBot.</p>
    ) : items == null ? (
      <p>Waiting for an inventory report.</p>
    ) : (
      <div className="sro-inventory-workspace">
        <div className="panel sro-inventory-stage">
          <EquipmentPaperdoll
            characterId={characterId}
            equipment={items}
            jobEquipment={jobItems}
            avatar={avatarItems}
          />
        </div>
        <div className="stack">
          {items.length ? (
            <ItemTable items={items} target={{ character: characterId, source: "equipment" }} />
          ) : (
            <section className="panel empty"><p>No equipment reported.</p></section>
          )}
        </div>
      </div>
    );
  } else if (carried && bag && viewMode === "grid") {
    content = (
      <div className="sro-inventory-workspace">
        <div className="panel sro-inventory-stage">
          <SlotGrid
            kind="carried"
            items={bag}
            size={bagCapacity}
            characterId={characterId}
            onPickRules={pickRulesHandler}
          />
          <EquipmentPaperdoll
            characterId={characterId}
            equipment={equipmentItems}
            jobEquipment={jobItems}
            avatar={avatarItems}
          />
        </div>
        <ItemCountSummary items={bag} characterId={characterId} source="carried" />
      </div>
    );
  } else if (items && viewMode === "grid" && kind !== "exchange") {
    content = items.length === 0 && job ? (
      <section className="panel empty"><p>No job equipment is worn.</p></section>
    ) : (
      <div className="sro-inventory-workspace">
        <div className="panel sro-inventory-stage">
          <SlotGrid
            kind={kind}
            items={items}
            size={sample?.contents?.size ?? Math.max(items.length, 1)}
            characterId={characterId}
            onPickRules={pickRulesHandler}
          />
        </div>
        <ItemCountSummary items={items} characterId={characterId} source={kind} />
      </div>
    );
  } else if (items?.length) {
    content = (
      <ItemTable
        items={items}
        target={{ character: characterId, source: kind }}
        showEquipmentDetails={!avatar}
        onPickRules={pickRulesHandler}
      />
    );
  } else if (items) {
    content = (
      <section className="panel empty">
        <p>
          {job
            ? "No job equipment is worn."
            : avatar
            ? t("avatarEmpty")
            : kind === "guild"
            ? "The latest publisher read contained no guild items."
            : "This container is empty."}
        </p>
      </section>
    );
  } else if (!carried && query.isPending) {
    content = <p role="status">Loading inventory…</p>;
  } else if (avatar) {
    content = <p>{t("avatarUnavailable")}</p>;
  } else if (sample) {
    content = (
      <p>
        {job
          ? "Job equipment is unavailable in this phBot report."
          : "This container is unavailable in phBot."}
      </p>
    );
  } else {
    content = <p>Waiting for an inventory report.</p>;
  }

  return (
    <div className="stack">
      <InventoryPickRuleEditor id={id} character={character} csrf={csrf} canWrite={canEditPickRules}
        item={rule?.item ?? null} itemPresent={ruleItemPresent} onClose={() => setRule(null)}
        returnFocus={() => ruleTrigger.current?.isConnected ? ruleTrigger.current : null} />
      <Tabs.Root value={kind} onValueChange={setKind} className="stack">
        <Tabs.List className="segmented inventory-tabs" aria-label="Inventory containers">
          {inventoryKinds.map((value) => {
            const Icon = inventoryTabIcons[value];
            return (
              <Tabs.Tab key={value} value={value} className={buttonVariants({ variant: "outline" })}>
                <Icon aria-hidden="true" />
                {value === "avatar" ? t("avatar") : inventoryTabs[value]}
              </Tabs.Tab>
            );
          })}
          <Tabs.Tab value="exchange" className={buttonVariants({ variant: "outline" })}>
            <ArrowLeftRight aria-hidden="true" />
            Exchange
          </Tabs.Tab>
        </Tabs.List>
        {inventoryKinds.map((value) => (
          <Tabs.Panel key={value} value={value} keepMounted={value === "carried"} className="stack">
            {value === kind && <>
              <div className="row sro-inventory-toolbar">
                <div className="actions">
                  {items && (
                    <span className="summary">
                      Item count: <strong>{items.length.toLocaleString(locale)}</strong>
                      {!job && (carried ? bagCapacity : sample?.contents?.size) ? `/${(carried ? bagCapacity : sample?.contents?.size ?? 0).toLocaleString(locale)}` : ""}
                    </span>
                  )}
                  {carried && typeof character.gold === "number" && (
                    <span className="sro-gold-chip">
                      <Coins aria-hidden="true" />
                      {character.gold.toLocaleString(locale)}
                    </span>
                  )}
                  {carried && bag && (
                    <small className="muted">
                      Last reported {new Date(receivedAt * 1000).toLocaleString(locale)}
                    </small>
                  )}
                  {!carried && sample && !query.isError && (
                    <small className="muted">
                      {sample.changed_at !== undefined && (
                        <>Changed {new Date(sample.changed_at * 1000).toLocaleString(locale)} · </>
                      )}
                      Last reported {new Date(sample.at * 1000).toLocaleString(locale)}
                    </small>
                  )}
                </div>
                <div className="actions">
                  <div className="segmented" role="group" aria-label="Inventory layout">
                    <Button
                      type="button"
                      size="sm"
                      variant={viewMode === "grid" ? "default" : "outline"}
                      aria-pressed={viewMode === "grid"}
                      onClick={() => setViewMode("grid")}
                    >
                      <LayoutGrid aria-hidden="true" />
                      Grid
                    </Button>
                    <Button
                      type="button"
                      size="sm"
                      variant={viewMode === "list" ? "default" : "outline"}
                      aria-pressed={viewMode === "list"}
                      onClick={() => setViewMode("list")}
                    >
                      <List aria-hidden="true" />
                      List
                    </Button>
                  </div>
                  {value === "carried" && canSort && <InventorySort character={id} />}
                  <RefreshContainer key={value} id={id} kind={value} />
                </div>
              </div>
              {kind === "guild" ? (
                <Suspense fallback={content}>
                  <GuildStorage character={id} fallback={content} />
                </Suspense>
              ) : content}
            </>}
          </Tabs.Panel>
        ))}
        <Tabs.Panel value="exchange" keepMounted className="stack">
          {kind === "exchange" && <p className="muted">Use phBot to send, confirm, or approve exchanges.</p>}
          <SavedProfileSettings key={`${id}:${canEditExchange}`} id={id} character={character} csrf={csrf} canWrite={canEditExchange}
            panel="exchange" section="Exchange" visible={kind === "exchange"} />
        </Tabs.Panel>
      </Tabs.Root>
    </div>
  );
}
