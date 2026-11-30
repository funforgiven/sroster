import { useState, type FormEvent } from "react";
import { useQuery } from "@tanstack/react-query";
import { api } from "./lib/api";
import { useParty } from "./lib/party";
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
  const ownServers = useParty();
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
