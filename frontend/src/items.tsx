import { useEffect, useState, type FormEvent } from "react";
import { Link } from "@tanstack/react-router";
import { useQuery } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { PageTour } from "./guided-tours";
import { api, type Item } from "./lib/api";
import { containerNames, display } from "./measurements";
import { ItemCard } from "./item-card";

const sourceNames = { ...containerNames, stall: "Stall" };

interface Match {
  character_id: number;
  server: string;
  character: string;
  source: keyof typeof sourceNames;
  at: number;
  item: Item;
}

export function ItemSearch() {
  const [text, setText] = useState("");
  const [term, setTerm] = useState<string | null>(null);
  const [source, setSource] = useState("all");
  const [offset, setOffset] = useState(0);
  useEffect(() => {
    const value = text.trim();
    const timer = window.setTimeout(() => {
      setTerm(Array.from(value).length >= 2 ? value : null);
      setOffset(0);
    }, 250);
    return () => window.clearTimeout(timer);
  }, [text]);
  const query = useQuery({
    enabled: term !== null,
    meta: { characterAccess: true },
    queryKey: ["items", term, source, offset],
    queryFn: () =>
      api<{
        items: Match[];
        next_offset: number | null;
        places: number;
        quantity_total: string;
        unknown_quantity_places: number;
      }>(
        "/api/items?" +
          new URLSearchParams({
            q: term ?? "",
            source,
            offset: String(offset),
          }),
      ),
    refetchInterval: 10000,
  });
  function search(e: FormEvent) {
    e.preventDefault();
    if (Array.from(text.trim()).length < 2) return;
    setOffset(0);
    setTerm(text.trim());
    if (text.trim() === term && offset === 0) void query.refetch();
  }
  const results = query.data;
  const quickScopes = [
    ["all", "Everywhere"],
    ["on_character", "Carried"],
    ["storage", "Storage"],
    ["guild", "Guild"],
    ["stall", "Stall"],
  ] as const;
  return (
    <>
      <div className="page-header">
        <div>
          <h1>Items</h1>
          <p>Find an item across every character’s bags, storage, or stall.</p>
        </div>
      </div>
      <PageTour tour="items" />
      <form className="filter-bar" onSubmit={search}>
        <div className="filter-search">
          <input
            type="search"
            aria-label="Item name"
            placeholder="Search by item name…"
            maxLength={120}
            value={text}
            onChange={(e) => setText(e.target.value)}
          />
        </div>
        <Button type="submit">Search</Button>
        <div className="segmented" role="group" aria-label="Quick container scope">
          {quickScopes.map(([value, label]) => (
            <Button
              key={value}
              type="button"
              variant={source === value ? "default" : "outline"}
              aria-pressed={source === value}
              onClick={() => {
                setSource(value);
                setOffset(0);
              }}
            >
              {label}
            </Button>
          ))}
        </div>
        <label>
          Container{" "}
          <select
            value={source}
            onChange={(e) => {
              setSource(e.target.value);
              setOffset(0);
            }}
          >
            <option value="all">Everywhere</option>
            <option value="on_character">Carried by character</option>
            {Object.entries(sourceNames).map(([value, label]) => (
              <option key={value} value={value}>
                {label}
              </option>
            ))}
          </select>
        </label>
      </form>
      {Array.from(text.trim()).length < 2 ? (
        <p role="status">
          Enter at least two characters. Search words can appear in any order.
        </p>
      ) : term !== text.trim() ? (
        <p role="status">Searching inventory…</p>
      ) : query.isError ? (
        <p role="alert">{query.error.message}</p>
      ) : query.isPending ? (
        <p role="status">Searching inventory…</p>
      ) : results && results.items.length > 0 ? (
        <section className="data-card">
          {results.quantity_total != null && (
            <div className="data-card-toolbar">
              <p role="status">
                {BigInt(results.quantity_total).toLocaleString()}{" "}
                {results.unknown_quantity_places ? "counted " : ""}
                {results.quantity_total === "1" ? "item" : "items"} in{" "}
                {results.places.toLocaleString()}{" "}
                {results.places === 1 ? "place" : "places"}
                {results.unknown_quantity_places > 0 &&
                  ` · Quantity unavailable in ${results.unknown_quantity_places} ${results.unknown_quantity_places === 1 ? "place" : "places"}`}
              </p>
            </div>
          )}
          <div className="table-scroll">
            <table>
              <thead>
                <tr>
                  {[
                    "Item",
                    "Quantity",
                    "Character",
                    "Container",
                    "Slot",
                    "Last reported",
                  ].map((h) => (
                    <th key={h}>{h}</th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {results.items.map(
                  ({ character_id, character, server, source, at, item }) => (
                    <tr key={`${character_id}-${source}-${item.slot}`}>
                      <td>
                        <ItemCard
                          item={item}
                          target={{
                            character: character_id,
                            source,
                            index: item.slot,
                          }}
                          label={item.name + (item.plus ? ` +${item.plus}` : "")}
                        />
                      </td>
                      <td>{display(item.quantity)}</td>
                      <td>
                        <Link
                          to="/characters/$id"
                          params={{ id: String(character_id) }}
                        >
                          {character}
                        </Link>
                        <br />
                        <small>{server}</small>
                      </td>
                      <td>{sourceNames[source]}</td>
                      <td>{item.slot}</td>
                      <td>{new Date(at * 1000).toLocaleString()}</td>
                    </tr>
                  ),
                )}
              </tbody>
            </table>
          </div>
        </section>
      ) : (
        <p>No matching items.</p>
      )}
      {term !== null &&
        term === text.trim() &&
        (offset > 0 || query.data?.next_offset != null) && (
          <nav aria-label="Result pages" className="actions">
            <Button
              variant="outline"
              disabled={!offset}
              onClick={() => setOffset(Math.max(0, offset - 50))}
            >
              Previous
            </Button>
            <Button
              variant="outline"
              disabled={query.data?.next_offset == null}
              onClick={() => {
                if (query.data?.next_offset != null)
                  setOffset(query.data.next_offset);
              }}
            >
              Next
            </Button>
          </nav>
        )}
    </>
  );
}
