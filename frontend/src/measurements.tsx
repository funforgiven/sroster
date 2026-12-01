import { lazy, Suspense, useRef, useState, type ComponentProps } from "react";
import { Tabs } from "@base-ui/react/tabs";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button, buttonVariants } from "./components/ui/button";
import { api, type Character, type Item } from "./lib/api";
import { inventoryCopy } from "./lib/inventory-copy";
import { useCopy, useLocale } from "./lib/locale";
import { InventorySort } from "./inventory-sort";
import { InventoryPickRuleEditor } from "./inventory-pick-rule-editor";
import { SavedProfileSettings } from "./profile-settings";
const InventoryTable = lazy(() => import("./item-table"));

const GuildStorage = lazy(() => import("./guild-storage"));

const numeric = new Intl.NumberFormat(undefined, { maximumFractionDigits: 1 });
export function display(value: unknown): string {
  if (value == null) return "—";
  if (typeof value === "number") return numeric.format(value);
  if (typeof value === "boolean") return value ? "Yes" : "No";
  if (Array.isArray(value)) return value.join(", ") || "—";
  if (typeof value === "object")
    return (
      Object.entries(value)
        .map(([k, v]) => `${k} ${v}`)
        .join(", ") || "—"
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
  return (
    <section className="panel">
      <h2>Inventory</h2>
      {items?.length ? (
        <ItemTable items={items} />
      ) : (
        <p>{items ? "Bag is empty." : "Waiting for an inventory report."}</p>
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
const inventoryKinds = Object.keys(inventoryTabs) as Kind[];
interface Snapshot {
  at: number;
  changed_at?: number;
  contents: { size: number; items: Item[] } | null;
}

export function useCharacterContainers(id: string, enabled = true) {
  return useQuery({
    meta: { characterAccess: true },
    queryKey: ["containers", id],
    queryFn: ({ signal }) => api<{ containers: Partial<Record<Kind, Snapshot>> }>(
      `/api/characters/${encodeURIComponent(id)}/containers`,
      { signal },
    ),
    enabled,
    refetchInterval: 10000,
    retry: false,
  });
}

function RefreshContainer({ id, kind }: { id: string; kind: Kind }) {
  const client = useQueryClient();
  const refresh = useMutation({
    mutationFn: async () => {
      const keys =
        kind === "carried" ? [["character", id]] : [["containers", id]];
      if (kind === "guild") keys.push(["guild-storage", id]);
      await Promise.all(
        keys.map((queryKey) =>
          client.refetchQueries(
            { queryKey, exact: true, type: "active" },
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
  const [kind, setKind] = useState<Kind | "exchange">("carried");
  const [rule, setRule] = useState<{ kind: Kind; item: Item & { model: number } } | null>(null);
  const ruleTrigger = useRef<HTMLButtonElement>(null);
  const query = useCharacterContainers(id, kind !== "carried" && kind !== "exchange");
  const sample = kind === "exchange" ? undefined : query.data?.containers[kind];
  const { inventory: bag, received_at: receivedAt } = character;
  const canSort = canWrite && character.online && character.sort_controls === true;
  const carried = kind === "carried";
  const avatar = kind === "avatar";
  const job = kind === "job_equipment";
  const items = carried ? bag : sample?.contents?.items;
  const ruleKind = kind === "carried" || kind === "pickup_pet" ? kind : null;
  const ruleItemPresent = rule !== null && rule.kind === kind && !(!carried && query.isError)
    && !!items?.some((item) => item.slot === rule.item.slot && item.model === rule.item.model && item.code === rule.item.code);
  let content;
  if (!carried && query.isError)
    content = <p role="alert">{query.error.message}</p>;
  else if (items?.length)
    content = (
      <ItemTable
        items={items}
        target={{ character: Number(id), source: kind }}
        showEquipmentDetails={!avatar}
        onPickRules={ruleKind !== null && typeof character.pick_rules_revision === "string" ? (item, origin) => {
          ruleTrigger.current = origin;
          setRule({ kind: ruleKind, item });
        } : undefined}
      />
    );
  else if (items)
    content = (
      <p>
        {job
          ? "No job equipment is worn."
          : avatar
          ? t("avatarEmpty")
          : kind === "guild"
          ? "The latest publisher read contained no guild items."
          : "This container is empty."}
      </p>
    );
  else if (!carried && query.isPending)
    content = <p role="status">Loading inventory…</p>;
  else if (avatar)
    content = <p>{t("avatarUnavailable")}</p>;
  else if (sample)
    content = (
      <p>
        {job
          ? "Job equipment is unavailable in this phBot report."
          : "This container is unavailable in phBot."}
      </p>
    );
  else
    content = <p>Waiting for an inventory report.</p>;
  return (
    <section className="panel">
      <h2>Inventory</h2>
      <InventoryPickRuleEditor id={id} character={character} csrf={csrf} canWrite={canEditPickRules}
        item={rule?.item ?? null} itemPresent={ruleItemPresent} onClose={() => setRule(null)}
        returnFocus={() => ruleTrigger.current?.isConnected ? ruleTrigger.current : null} />
      <Tabs.Root value={kind} onValueChange={setKind}>
        <Tabs.List className="segmented inventory-tabs" aria-label="Inventory containers">
          {inventoryKinds.map((value) => (
            <Tabs.Tab key={value} value={value} className={buttonVariants({ variant: "outline" })}>
              {value === "avatar" ? t("avatar") : inventoryTabs[value]}
            </Tabs.Tab>
          ))}
          <Tabs.Tab value="exchange" className={buttonVariants({ variant: "outline" })}>Exchange</Tabs.Tab>
        </Tabs.List>
        {inventoryKinds.map((value) => (
          <Tabs.Panel key={value} value={value} keepMounted={value === "carried"}>
            {value === "carried" && canSort && <InventorySort character={id} />}
            {value === kind && <>
              <RefreshContainer key={value} id={id} kind={value} />
              {carried && bag && (
                <p>Last reported {new Date(receivedAt * 1000).toLocaleString()}</p>
              )}
              {!carried && sample && !query.isError && (
                <p>
                  {sample.changed_at !== undefined && (
                    <>
                      Current state first observed{" "}
                      {new Date(sample.changed_at * 1000).toLocaleString()} ·{" "}
                    </>
                  )}
                  Last reported {new Date(sample.at * 1000).toLocaleString()}
                  {sample.contents && !job &&
                    ` · ${sample.contents.items.length} of ${sample.contents.size} slots occupied`}
                </p>
              )}
              {kind === "guild" ? (
                <Suspense fallback={content}>
                  <GuildStorage character={id} fallback={content} />
                </Suspense>
              ) : content}
            </>}
          </Tabs.Panel>
        ))}
        <Tabs.Panel value="exchange" keepMounted>
          {kind === "exchange" && <p>Use phBot to send, confirm, or approve exchanges.</p>}
          <SavedProfileSettings key={`${id}:${canEditExchange}`} id={id} character={character} csrf={csrf} canWrite={canEditExchange}
            panel="exchange" section="Exchange" visible={kind === "exchange"} />
        </Tabs.Panel>
      </Tabs.Root>
    </section>
  );
}
