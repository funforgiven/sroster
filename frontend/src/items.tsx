import { useState, type FormEvent } from "react";
import { Link } from "@tanstack/react-router";
import { useQuery } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { api, type Item } from "./lib/api";
import { containerNames, display } from "./measurements";

interface Match {
  character_id: number;
  server: string;
  character: string;
  source: keyof typeof containerNames;
  at: number;
  item: Item;
}

export function ItemSearch() {
  const [text, setText] = useState("");
  const [term, setTerm] = useState("");
  const [source, setSource] = useState("all");
  const [offset, setOffset] = useState(0);
  const query = useQuery({
    meta: { characterAccess: true },
    queryKey: ["items", term, source, offset],
    queryFn: () =>
      api<{ items: Match[]; next_offset: number | null }>(
        "/api/items?" +
          new URLSearchParams({ q: term, source, offset: String(offset) }),
      ),
    refetchInterval: 10000,
  });
  function search(e: FormEvent) {
    e.preventDefault();
    setOffset(0);
    setTerm(text.trim());
    if (text.trim() === term && offset === 0) void query.refetch();
  }
  const entries = query.data?.items;
  return (
    <>
      <h1>Items</h1>
      <form className="panel actions" onSubmit={search}>
        <label>
          Item name{" "}
          <input
            type="search"
            maxLength={120}
            value={text}
            onChange={(e) => setText(e.target.value)}
          />
        </label>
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
            {Object.entries(containerNames).map(([value, label]) => (
              <option key={value} value={value}>
                {label}
              </option>
            ))}
          </select>
        </label>
        <Button type="submit">Search</Button>
      </form>
      {query.isError ? (
        <p role="alert">{query.error.message}</p>
      ) : query.isPending ? (
        <p role="status">Searching inventory…</p>
      ) : entries?.length ? (
        <div className="panel table-scroll">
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
              {entries.map(
                ({ character_id, character, server, source, at, item }) => (
                  <tr key={`${character_id}-${source}-${item.slot}`}>
                    <td>
                      {item.name}
                      {item.plus ? ` +${item.plus}` : ""}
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
                    <td>{containerNames[source]}</td>
                    <td>{item.slot}</td>
                    <td>{new Date(at * 1000).toLocaleString()}</td>
                  </tr>
                ),
              )}
            </tbody>
          </table>
        </div>
      ) : (
        <p>No matching items.</p>
      )}
      {(offset > 0 || query.data?.next_offset != null) && (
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
