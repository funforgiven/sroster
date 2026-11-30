import { useState, type FormEvent } from "react";
import { useQuery, useMutation, useQueryClient } from "@tanstack/react-query";
import { api } from "./lib/api";
import { useSession } from "./lib/session";
import { Button } from "./components/ui/button";
import { ItemCard } from "./item-card";
import { PageTour } from "./guided-tours";

import {
  itemCategories as groups,
  type ItemCategory as Category,
} from "./lib/item-categories";

type Item = {
  name: string;
  category: Exclude<Category, "all">;
  quantity: number;
  unit_gold: number;
};
type Listing = Item & { seller: string };
type Catalog = {
  server: string | null;
  servers: string[];
  listings: Listing[];
  next: number | null;
};

export default function Market() {
  const session = useSession();
  const [server, setServer] = useState("");
  const [category, setCategory] = useState<Category>("all");
  const [sort, setSort] = useState("cheapest");
  const [text, setText] = useState("");
  const [term, setTerm] = useState("");
  const [offset, setOffset] = useState(0);
  const params = new URLSearchParams({
    category,
    sort,
    q: term,
    offset: String(offset),
  });
  if (server) params.set("server", server);
  const query = useQuery({
    queryKey: ["public-market", server, category, sort, term, offset],
    queryFn: () =>
      api<Catalog>("/api/public/market?" + params, { credentials: "omit" }),
    refetchInterval: 5000,
  });
  const ownServers = useQuery({
    queryKey: ["party"],
    enabled: !!session.data?.user,
    queryFn: () => api<import("./lib/api").Party>("/api/party"),
  });
  const options = [
    ...new Set([
      ...(query.data?.servers ?? []),
      ...(session.data?.user
        ? (ownServers.data?.members.map((c) => c.server) ?? [])
        : []),
      ...(server ? [server] : []),
    ]),
  ].sort();
  // An empty market may still have an authenticated player's home server.
  const listed = query.data?.server ?? server;
  function search(e: FormEvent) {
    e.preventDefault();
    setTerm(text.trim());
    setOffset(0);
  }
  return (
    <>
      <h1>Market</h1>
      <PageTour tour="market" />
      <p>Items for sale in open stalls their owners have shared.</p>
      <form className="panel actions" onSubmit={search}>
        <label>
          Server{" "}
          <select
            value={listed ?? ""}
            onChange={(e) => {
              setServer(e.target.value);
              setOffset(0);
            }}
          >
            {!listed && <option value="">Choose a server</option>}
            {options.map((s) => (
              <option key={s}>{s}</option>
            ))}
          </select>
        </label>
        <label>
          Item{" "}
          <input
            type="search"
            maxLength={120}
            value={text}
            onChange={(e) => setText(e.target.value)}
          />
        </label>
        <Button type="submit">Search</Button>
        <label>
          Sort{" "}
          <select
            value={sort}
            onChange={(e) => {
              setSort(e.target.value);
              setOffset(0);
            }}
          >
            <option value="cheapest">Cheapest</option>
            <option value="dearest">Dearest</option>
            <option value="name">By name</option>
          </select>
        </label>
      </form>
      <div className="actions" role="group" aria-label="Item category">
        {(Object.keys(groups) as Category[]).map((c) => (
          <Button
            key={c}
            variant={category === c ? "default" : "outline"}
            aria-pressed={category === c}
            onClick={() => {
              setCategory(c);
              setOffset(0);
            }}
          >
            {groups[c]}
          </Button>
        ))}
      </div>
      {query.error ? (
        <p role="alert">{query.error.message}</p>
      ) : !query.data ? (
        <p role="status">Loading market…</p>
      ) : query.data.listings.length ? (
        <div className="panel table-scroll">
          <table>
            <thead>
              <tr>
                <th>Item</th>
                <th>Category</th>
                <th>Seller</th>
                <th>Quantity</th>
                <th>Gold per item</th>
              </tr>
            </thead>
            <tbody>
              {query.data.listings.map((item, i) => (
                <tr key={i}>
                  <td>
                    <ItemCard item={item} />
                  </td>
                  <td>{groups[item.category]}</td>
                  <td>{item.seller}</td>
                  <td>{item.quantity.toLocaleString()}</td>
                  <td>{item.unit_gold.toLocaleString()}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      ) : (
        <p>
          {term || category !== "all"
            ? "No matching items."
            : "No open stall listings" + (listed ? " on " + listed : "") + "."}
        </p>
      )}
      {(offset > 0 || query.data?.next != null) && (
        <nav className="actions" aria-label="Market pages">
          <Button
            variant="outline"
            disabled={!offset}
            onClick={() => setOffset(Math.max(0, offset - 50))}
          >
            Previous
          </Button>
          <Button
            variant="outline"
            disabled={query.data?.next == null}
            onClick={() => setOffset(query.data!.next!)}
          >
            Next
          </Button>
        </nav>
      )}
    </>
  );
}

type Stall = {
  latest: { at: number; open: boolean; fresh: boolean } | null;
  items: (Item & { slot: number })[];
  publication: { revision: number; enabled: boolean } | null;
};
export function CharacterStall({ id, csrf, canPublish }: { id: number; csrf: string; canPublish: boolean }) {
  const cache = useQueryClient();
  const [open, setOpen] = useState(true);
  const path = "/api/characters/" + id + "/stall";
  const key = ["character-stall", id];
  const query = useQuery({
    queryKey: key,
    meta: { characterAccess: true },
    queryFn: () => api<Stall>(path),
    enabled: open,
    refetchInterval: open ? 10000 : false,
  });
  const consent = useMutation({
    mutationFn: (next: { revision: number; enabled: boolean }) =>
      api<void>(path, {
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
  return (
    <details className="panel" open={open} onToggle={(e) => setOpen(e.currentTarget.open)}>
      <summary>Stall</summary>
      {open &&
        (query.error ? (
          <p role="alert">{query.error.message}</p>
        ) : !stall ? (
          <p role="status">Loading stall…</p>
        ) : (
          <>
            <p>
              {!stall.latest
                ? "Waiting for a stall report."
                : (stall.latest.open ? "Open" : "Closed") +
                  (stall.latest.fresh ? "" : " · stale") +
                  " · " +
                  new Date(stall.latest.at * 1000).toLocaleString()}
            </p>
            {stall.items.length > 0 && (
              <div className="table-scroll">
                <table>
                  <thead>
                    <tr>
                      <th>Slot</th>
                      <th>Item</th>
                      <th>Quantity</th>
                      <th>Gold per item</th>
                    </tr>
                  </thead>
                  <tbody>
                    {stall.items.map((item) => (
                      <tr key={item.slot}>
                        <td>{item.slot}</td>
                        <td>
                          <ItemCard
                            item={item}
                            target={{
                              character: id,
                              source: "stall",
                              index: item.slot,
                            }}
                          />
                        </td>
                        <td>{item.quantity.toLocaleString()}</td>
                        <td>{item.unit_gold.toLocaleString()}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            )}
            {stall.publication && (
              <div>
                <p>
                  Publishing makes this character’s name, server, sale items,
                  quantities and prices visible to anyone while the stall is
                  open and reporting.
                </p>
                <Button
                  variant="outline"
                  aria-pressed={stall.publication.enabled}
                  disabled={!canPublish || consent.isPending}
                  onClick={() =>
                    consent.mutate({
                      revision: stall.publication!.revision,
                      enabled: !stall.publication!.enabled,
                    })
                  }
                >
                  {stall.publication.enabled
                    ? "Stop publishing stall"
                    : "Publish stall to market"}
                </Button>
              </div>
            )}
            {consent.error && <p role="alert">{consent.error.message}</p>}
          </>
        ))}
    </details>
  );
}
