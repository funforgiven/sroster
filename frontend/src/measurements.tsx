import { lazy, Suspense, useEffect, useRef, useState, type ComponentProps } from "react";
import { Tabs } from "@base-ui/react/tabs";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  Archive, ArrowLeftRight, Backpack, Briefcase, Building2, Coins, LayoutGrid, List,
  PawPrint, Shield, ShoppingBag, Sparkles, Truck, type LucideIcon,
} from "lucide-react";
import { Button, buttonVariants } from "./components/ui/button";
import { api, ApiError, type Character, type InventoryCount, type Item } from "./lib/api";
import { characterCopy } from "./lib/character-copy";
import { containerCopy, containerTabCopy, inventoryCopy } from "./lib/inventory-copy";
import { useLiveView } from "./lib/live-views";
import { copyFor, useCopy, useLocale, type Locale } from "./lib/locale";
import { useCharacterTab } from "./lib/use-character-tab";
import { InventorySort } from "./inventory-sort";
import { InventoryPickRuleEditor } from "./inventory-pick-rule-editor";
import { EquipmentPaperdoll, FIRST_CARRIED_SLOT, ItemCountSummary, SlotGrid } from "./inventory-grid";
import { SavedProfileSettings } from "./profile-settings";
import { RequestErrorText } from "./request-error-text";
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

export function ReportedBuffs({ character }: { character: Pick<Character, "buffs" | "online"> }) {
  const t = useCopy(characterCopy);
  const locale = useLocale();
  const buffs = character.buffs;
  return (
    <div>
      <dt>{t(character.online ? "activeBuffs" : "lastReportedBuffs")}</dt>
      <dd>{buffs == null ? t("buffsUnavailable") : buffs.length ? display(buffs, locale) : t("noActiveBuffs")}</dd>
    </div>
  );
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

export function Inventory({ items, renderItem }: {
  items?: Item[] | null;
  renderItem?: ComponentProps<typeof InventoryTable>["renderItem"];
}) {
  const t = useCopy(inventoryCopy);
  return (
    <section className="panel">
      <h2>{t("inventory")}</h2>
      {items?.length ? (
        <ItemTable items={items} label={t("inventory")} renderItem={renderItem} />
      ) : (
        <p>{t(items ? "bagEmpty" : "bagUnavailable")}</p>
      )}
    </section>
  );
}

type Kind = keyof typeof containerCopy;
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
const inventoryKinds = Object.keys(containerTabCopy) as Kind[];
interface Snapshot {
  at: number;
  report_at?: number;
  changed_at?: number;
  contents: { size: number; items: Item[] } | null;
}
type ContainerResponse = {
  containers: Partial<Record<Kind, Snapshot>>;
  counts?: Partial<Record<Kind, { report_at: number | null; groups: InventoryCount[] | null }>>;
};

export function useCharacterContainers(id: string, enabled = true,
  { carriedAndWorn = false, includeCounts = false } = {}) {
  const queryKey = ["containers", id, ...(carriedAndWorn ? ["carried-and-worn"] : []), ...(includeCounts ? ["counts"] : [])];
  const search = new URLSearchParams();
  if (carriedAndWorn) search.set("carried_and_worn", "true");
  if (includeCounts) search.set("include_counts", "true");
  const live = useLiveView({ topic: "containers", character: Number(id), carried_and_worn: carriedAndWorn,
    ...(includeCounts ? { include_counts: true } : {}) }, queryKey, enabled);
  return useQuery({
    meta: { characterAccess: true },
    queryKey,
    queryFn: ({ signal }) => api<ContainerResponse>(
      `/api/characters/${encodeURIComponent(id)}/containers${search.size ? `?${search}` : ""}`,
      { signal },
    ),
    enabled,
    refetchInterval: live ? false : carriedAndWorn ? 2000 : 10000,
    refetchOnWindowFocus: !live,
    retry: false,
  });
}

function RefreshContainer({ id, kind }: { id: string; kind: Kind }) {
  const t = useCopy(inventoryCopy);
  const container = useCopy(containerCopy);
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
        {t(refresh.isPending ? "refreshing" : "refresh")}
      </Button>
      {refresh.isSuccess && (
        <span role="status">
          {t("refreshed", { container: container(kind) })}
        </span>
      )}
      {refresh.isError && <span role="alert"><RequestErrorText error={refresh.error} /></span>}
    </>
  );
}

export function CharacterInventory({
  id, character, csrf, canWrite, canEditExchange, canEditPickRules,
}: {
  id: string; character: Character; csrf: string; canWrite: boolean; canEditExchange: boolean; canEditPickRules: boolean;
}) {
  const t = useCopy(inventoryCopy);
  const tab = useCopy(containerTabCopy);
  const labels = useCopy(characterCopy);
  const locale = useLocale();
  const [kind, setKind] = useCharacterTab(id, "inventory");
  const [viewMode, setViewMode] = useState<"grid" | "list">("grid");
  const [rule, setRule] = useState<{ kind: Kind; item: Item & { model: number } } | null>(null);
  const ruleTrigger = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    setRule((current) => current?.kind === kind ? current : null);
  }, [kind]);
  const carried = kind === "carried";
  const query = useCharacterContainers(id, kind !== "exchange", {
    carriedAndWorn: character.online && (carried || kind === "equipment" || kind === "job_equipment"),
    includeCounts: kind !== "exchange",
  });
  const accessLost = query.error instanceof ApiError && [401, 403, 404].includes(query.error.status);
  const sample = kind === "exchange" ? undefined : query.data?.containers[kind];
  const bagSample = carried && !query.isError &&
    (sample?.report_at == null || character.reported_at == null || sample.report_at === character.reported_at)
    ? sample : undefined;
  const countFrame = kind === "exchange" || query.isError ? undefined : query.data?.counts?.[kind];
  const counts = !carried || bagSample || (!sample && countFrame?.report_at === character.reported_at)
    ? countFrame?.groups : undefined;
  const liveBag = bagSample?.contents;
  const bag = bagSample ? liveBag?.items : character.inventory;
  const receivedAt = bagSample?.at ?? character.received_at;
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
  const visibleCapacity = job ? undefined : carried ? bagCapacity : sample?.contents?.size;

  let content;
  if (query.isError && (!carried || accessLost)) {
    content = <p role="alert"><RequestErrorText error={query.error} /></p>;
  } else if (kind === "equipment" && viewMode === "grid") {
    content = items == null && query.isPending ? (
      <p role="status">{t("loadingInventory")}</p>
    ) : items == null && sample ? (
      <p>{t("containerUnavailable")}</p>
    ) : items == null ? (
      <p>{t("bagUnavailable")}</p>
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
            <section className="panel empty"><p>{t("noEquipment")}</p></section>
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
        <ItemCountSummary items={bag} groups={counts} loading={query.isPending || query.isFetching}
          characterId={characterId} source="carried" />
      </div>
    );
  } else if (items && viewMode === "grid" && kind !== "exchange") {
    content = items.length === 0 && job ? (
      <section className="panel empty"><p>{t("noJobEquipment")}</p></section>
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
        <ItemCountSummary items={items} groups={counts} loading={query.isPending} characterId={characterId} source={kind} />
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
          {t(job ? "noJobEquipment" : avatar ? "avatarEmpty" : kind === "guild" ? "noGuildItems" : "containerEmpty")}
        </p>
      </section>
    );
  } else if (!carried && query.isPending) {
    content = <p role="status">{t("loadingInventory")}</p>;
  } else if (avatar) {
    content = <p>{t("avatarUnavailable")}</p>;
  } else if (sample) {
    content = (
      <p>
        {t(job ? "jobEquipmentUnavailable" : "containerUnavailable")}
      </p>
    );
  } else {
    content = <p>{t("bagUnavailable")}</p>;
  }

  return (
    <div className="stack">
      <InventoryPickRuleEditor id={id} character={character} csrf={csrf} canWrite={canEditPickRules}
        item={rule?.kind === kind ? rule.item : null} itemPresent={ruleItemPresent} onClose={() => setRule(null)}
        returnFocus={() => ruleTrigger.current?.isConnected ? ruleTrigger.current : null} />
      <Tabs.Root value={kind} onValueChange={setKind} className="stack">
        <Tabs.List className="segmented inventory-tabs" aria-label={t("containers")}>
          {inventoryKinds.map((value) => {
            const Icon = inventoryTabIcons[value];
            return (
              <Tabs.Tab key={value} value={value} className={buttonVariants({ variant: "outline" })}>
                <Icon aria-hidden="true" />
                {tab(value)}
              </Tabs.Tab>
            );
          })}
          <Tabs.Tab value="exchange" className={buttonVariants({ variant: "outline" })}>
            <ArrowLeftRight aria-hidden="true" />
            {t("exchange")}
          </Tabs.Tab>
        </Tabs.List>
        {inventoryKinds.map((value) => (
          <Tabs.Panel key={value} value={value} keepMounted={value === "carried"} className="stack">
            {value === kind && <>
              <div className="row sro-inventory-toolbar">
                <div className="actions">
                  {items && (
                    <span className="summary">
                      {t("itemCount", { count: items.length.toLocaleString(locale) +
                        (visibleCapacity ? `/${visibleCapacity.toLocaleString(locale)}` : "") })}
                    </span>
                  )}
                  {carried && typeof character.gold === "number" && (
                    <span className="sro-gold-chip">
                      <Coins aria-hidden="true" />
                      {character.gold.toLocaleString(locale)}
                    </span>
                  )}
                  {kind === "storage" && !query.isError && (
                    <span className="sro-gold-chip">
                      <Coins aria-hidden="true" />
                      {labels("storageGold")}{" "}
                      {display(character.bank_gold, locale)}
                    </span>
                  )}
                  {carried && bag && (
                    <small className="muted">
                      {t("reportedAt", { time: new Date(receivedAt * 1000).toLocaleString(locale) })}
                    </small>
                  )}
                  {!carried && sample && !query.isError && (
                    <small className="muted">
                      {sample.changed_at !== undefined && (
                        <>{t("changedAt", { time: new Date(sample.changed_at * 1000).toLocaleString(locale) })} · </>
                      )}
                      {t("reportedAt", { time: new Date(sample.at * 1000).toLocaleString(locale) })}
                    </small>
                  )}
                </div>
                <div className="actions">
                  <div className="segmented" role="group" aria-label={t("inventoryLayout")}>
                    <Button
                      type="button"
                      size="sm"
                      variant={viewMode === "grid" ? "default" : "outline"}
                      aria-pressed={viewMode === "grid"}
                      onClick={() => setViewMode("grid")}
                    >
                      <LayoutGrid aria-hidden="true" />
                      {t("grid")}
                    </Button>
                    <Button
                      type="button"
                      size="sm"
                      variant={viewMode === "list" ? "default" : "outline"}
                      aria-pressed={viewMode === "list"}
                      onClick={() => setViewMode("list")}
                    >
                      <List aria-hidden="true" />
                      {t("list")}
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
          {kind === "exchange" && <p className="muted">{t("exchangeHelp")}</p>}
          <SavedProfileSettings key={`${id}:${canEditExchange}`} id={id} character={character} csrf={csrf} canWrite={canEditExchange}
            panel="exchange" section="Exchange" visible={kind === "exchange"} />
        </Tabs.Panel>
      </Tabs.Root>
    </div>
  );
}
