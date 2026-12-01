import { useState } from "react";
import { Tabs } from "@base-ui/react/tabs";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button, buttonVariants } from "./components/ui/button";
import { ItemCard } from "./item-card";
import { api, type Character } from "./lib/api";
import type { ItemCategory } from "./lib/item-categories";
import { SavedProfileSettings } from "./profile-settings";
import { StallFilter } from "./stall-filter";
import { StallInventory } from "./stall-inventory";

type Stall = {
  latest: { at: number; open: boolean; fresh: boolean } | null;
  items: { slot: number; name: string; category: Exclude<ItemCategory, "all">; quantity: number; unit_gold: number }[];
  publication: { revision: number; enabled: boolean } | null;
};

function StallListing({ id, csrf, canPublish }: { id: number; csrf: string; canPublish: boolean }) {
  const cache = useQueryClient();
  const path = `/api/characters/${id}/stall`;
  const key = ["character-stall", id];
  const query = useQuery({
    queryKey: key,
    meta: { characterAccess: true },
    queryFn: ({ signal }) => api<Stall>(path, { signal }),
    refetchInterval: 10000,
  });
  const consent = useMutation({
    mutationFn: (next: { revision: number; enabled: boolean }) => api<void>(path, {
      method: "PUT",
      headers: { "Content-Type": "application/json", "X-CSRF-Token": csrf },
      body: JSON.stringify(next),
    }),
    onSettled: () => {
      void cache.invalidateQueries({ queryKey: key });
      void cache.invalidateQueries({ queryKey: ["public-market"] });
    },
  });

  const stall = query.data;
  const publication = stall?.publication;
  return <div className="stack">
    <h2>Current stall</h2>
    {query.error ? <p role="alert">{query.error.message}</p> : !stall ? <p role="status">Loading stall…</p> : <>
      <p>{!stall.latest ? "Waiting for a stall report." :
        `${stall.latest.open ? "Open" : "Closed"}${stall.latest.fresh ? "" : " · stale"} · ${new Date(stall.latest.at * 1000).toLocaleString()}`}</p>
      {publication && <div className="stack">
        <p>Publishing makes this character’s name, server, sale items, quantities and prices visible to anyone while the stall is open and reporting.</p>
        <div className="actions"><Button variant="outline" aria-pressed={publication.enabled}
          disabled={!canPublish || consent.isPending}
          onClick={() => consent.mutate({ revision: publication.revision, enabled: !publication.enabled })}>
          {publication.enabled ? "Stop publishing stall" : "Publish stall to market"}
        </Button></div>
      </div>}
      {consent.error && <p role="alert">{consent.error.message}</p>}
      {stall.items.length > 0 ? <div className="table-scroll"><table>
        <thead><tr><th scope="col">Slot</th><th scope="col">Item</th><th scope="col">Quantity</th><th scope="col">Gold per item</th></tr></thead>
        <tbody>{stall.items.map((item) => <tr key={item.slot}>
          <td>{item.slot}</td>
          <th scope="row"><ItemCard item={item} target={{ character: id, source: "stall", index: item.slot }} /></th>
          <td>{item.quantity.toLocaleString()}</td><td>{item.unit_gold.toLocaleString()}</td>
        </tr>)}</tbody>
      </table></div> : stall.latest?.open && <p>No items currently listed.</p>}
    </>}
  </div>;
}

export default function CharacterStall({ id, character, csrf, canWrite, canPublish, compact }: {
  id: string; character: Character; csrf: string; canWrite: boolean; canPublish: boolean; compact?: boolean;
}) {
  const [tab, setTab] = useState<"stall" | "inventory" | "filter" | "options">("stall");
  const [filterItem, setFilterItem] = useState<number>();
  const [open, setOpen] = useState(true);
  const listing = <StallListing id={character.id} csrf={csrf} canPublish={canPublish} />;
  if (compact) return <details className="panel" open={open} onToggle={(event) => setOpen(event.currentTarget.open)}>
    <summary>Stall</summary>
    {open && listing}
  </details>;
  return <Tabs.Root value={tab} onValueChange={(next) => { setFilterItem(undefined); setTab(next); }} className="stack">
    <Tabs.List className="actions inventory-tabs" aria-label="Stall views">
      <Tabs.Tab value="stall" className={buttonVariants({ variant: "outline" })}>Stall</Tabs.Tab>
      <Tabs.Tab value="inventory" className={buttonVariants({ variant: "outline" })}>Inventory</Tabs.Tab>
      <Tabs.Tab value="filter" className={buttonVariants({ variant: "outline" })}>Filter</Tabs.Tab>
      <Tabs.Tab value="options" className={buttonVariants({ variant: "outline" })}>Options</Tabs.Tab>
    </Tabs.List>
    <Tabs.Panel value="stall"><section className="panel">{listing}</section></Tabs.Panel>
    <Tabs.Panel value="inventory"><StallInventory id={id} character={character} onRule={(model) => {
      setFilterItem(model);
      setTab("filter");
    }} /></Tabs.Panel>
    <Tabs.Panel value="filter"><StallFilter key={filterItem} id={id} character={character} csrf={csrf} canWrite={canWrite}
      initialSearch={filterItem?.toString()} /></Tabs.Panel>
    <Tabs.Panel value="options" keepMounted>
      <SavedProfileSettings id={id} character={character} csrf={csrf} canWrite={canWrite}
        panel="stall_options" section="Options" visible={tab === "options"} />
    </Tabs.Panel>
  </Tabs.Root>;
}
