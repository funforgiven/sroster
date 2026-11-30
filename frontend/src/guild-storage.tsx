import { useState, type ReactNode } from "react";
import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { api, type Item } from "./lib/api";
import { ItemTable } from "./measurements";

type Observer = {
  character_id: number;
  character: string;
  at: number;
  changed_at: number;
  available: boolean;
  contents: { size: number; gold?: number; items: Item[] };
};
type Guild = { server: string; guild: string; observers: Observer[] };

function GuildStore({ guild }: { guild: Guild }) {
  const [selected, choose] = useState<number | null>(null);
  const latest = guild.observers[0];
  const sample =
    guild.observers.find((o) => o.character_id === selected) ?? latest;
  return (
    <section className="panel">
      <h3>
        {guild.guild} · {guild.server}
      </h3>
      <p>
        Last reported by{" "}
        <Link to="/characters/$id" params={{ id: String(latest.character_id) }}>
          {latest.character}
        </Link>{" "}
        on {new Date(latest.at * 1000).toLocaleString()}.
      </p>
      {guild.observers.length > 1 && (
        <label>
          Storage observed by{" "}
          <select
            value={selected ?? ""}
            onChange={(e) =>
              choose(e.target.value ? Number(e.target.value) : null)
            }
          >
            <option value="">Latest observer</option>
            {guild.observers.map((o) => (
              <option key={o.character_id} value={o.character_id}>
                {o.character}
              </option>
            ))}
          </select>
        </label>
      )}
      <p>
        Current contents first observed by {sample.character} on{" "}
        {new Date(sample.changed_at * 1000).toLocaleString()}.
      </p>
      {!sample.available && (
        <p role="status">
          Showing the last confirmed contents. Guild storage is currently
          unavailable to this reporter.
        </p>
      )}
      <p>
        Gold{" "}
        {sample.contents.gold === undefined
          ? "unavailable"
          : sample.contents.gold.toLocaleString()}{" "}
        · {sample.contents.items.length} of {sample.contents.size} slots
        occupied
      </p>
      {sample.contents.items.length ? (
        <ItemTable
          items={sample.contents.items}
          target={
            sample.available
              ? { character: sample.character_id, source: "guild" }
              : undefined
          }
        />
      ) : (
        <p>The observed guild storage was empty.</p>
      )}
    </section>
  );
}

export default function GuildStorage({
  character,
  fallback,
}: {
  character?: string;
  fallback?: ReactNode;
}) {
  const query = useQuery({
    queryKey: ["guild-storage", character ?? "all"],
    meta: { characterAccess: true },
    queryFn: () =>
      api<{ guilds: Guild[] }>(
        "/api/history/guild-storage" +
          (character ? "?" + new URLSearchParams({ character }) : ""),
      ),
    refetchInterval: 10000,
  });
  return (
    <>
      <h2>Guild storage observations</h2>
      {query.isError ? (
        <p role="alert">{query.error.message}</p>
      ) : !query.data ? (
        <p role="status">Loading guild storage…</p>
      ) : query.data.guilds.length ? (
        query.data.guilds.map((g) => (
          <GuildStore
            key={JSON.stringify([
              g.server,
              g.guild,
              g.observers.map((o) => o.character_id).sort((a, b) => a - b),
            ])}
            guild={g}
          />
        ))
      ) : (
        <>
          <p>
            No confirmed guild storage yet. A character in the guild must open
            it in game before phBot can report its contents.
          </p>
          {fallback}
        </>
      )}
    </>
  );
}
