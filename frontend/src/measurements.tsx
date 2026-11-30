import { lazy, Suspense, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { api, type Item } from "./lib/api";
import type { CardTarget } from "./item-card";
import { InventorySort } from "./inventory-sort";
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
export function ItemTable({
  items,
  target,
}: {
  items: Item[];
  target?: Omit<CardTarget, "index">;
}) {
  return (
    <Suspense fallback={<p role="status">Loading inventory…</p>}>
      <InventoryTable items={items} target={target} />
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
  job_pouch: "Job pouch",
  pickup_pet: "Pickup pet",
  transport: "Transport",
  storage: "Personal storage",
  guild: "Guild storage",
};
type Kind = keyof typeof containerNames;
interface Snapshot {
  at: number;
  changed_at?: number;
  contents: { size: number; items: Item[] } | null;
}

export function useCharacterContainers(id: string, enabled = true) {
  return useQuery({
    meta: { characterAccess: true },
    queryKey: ["containers", id],
    queryFn: () => api<{ containers: Partial<Record<Kind, Snapshot>> }>(
      `/api/characters/${encodeURIComponent(id)}/containers`,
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
  id,
  bag,
  canSort,
  receivedAt,
}: {
  id: string;
  bag?: Item[];
  canSort: boolean;
  receivedAt: number;
}) {
  const [kind, setKind] = useState<Kind>("carried");
  const query = useCharacterContainers(id, kind !== "carried");
  const sample = query.data?.containers[kind];
  const carried = kind === "carried";
  const items = carried ? bag : sample?.contents?.items;
  let content;
  if (!carried && query.isError)
    content = <p role="alert">{query.error.message}</p>;
  else if (items?.length)
    content = (
      <ItemTable
        items={items}
        target={{ character: Number(id), source: kind }}
      />
    );
  else if (items)
    content = (
      <p>
        {kind === "guild"
          ? "The latest publisher read contained no guild items."
          : "This container is empty."}
      </p>
    );
  else if (!carried && query.isPending)
    content = <p role="status">Loading inventory…</p>;
  else
    content = (
      <p>
        {sample
          ? "This container is unavailable in phBot."
          : "Waiting for an inventory report."}
      </p>
    );
  return (
    <section className="panel">
      <h2>Inventory</h2>
      <label>
        Container{" "}
        <select value={kind} onChange={(e) => setKind(e.target.value as Kind)}>
          {Object.entries(containerNames).map(([key, label]) => (
            <option key={key} value={key}>
              {label}
            </option>
          ))}
        </select>
      </label>
      <RefreshContainer key={kind} id={id} kind={kind} />
      {carried && bag && (
        <p>Last reported {new Date(receivedAt * 1000).toLocaleString()}</p>
      )}
      {canSort && (
        <div hidden={!carried}>
          <InventorySort character={id} />
        </div>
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
          {sample.contents &&
            ` · ${sample.contents.items.length} of ${sample.contents.size} slots occupied`}
        </p>
      )}
      {kind === "guild" ? (
        <Suspense fallback={content}>
          <GuildStorage character={id} fallback={content} />
        </Suspense>
      ) : (
        content
      )}
    </section>
  );
}
