import { useState, type ReactNode } from "react";
import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { api, type Item } from "./lib/api";
import { guildStorageCopy } from "./lib/history-measurement-copy";
import { useCopy, useLocale } from "./lib/locale";
import { ItemTable } from "./measurements";
import { RequestErrorText } from "./request-error-text";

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
  const locale = useLocale();
  const t = useCopy(guildStorageCopy);
  const [selected, choose] = useState<number | null>(null);
  const latest = guild.observers[0];
  const sample =
    guild.observers.find((o) => o.character_id === selected) ?? latest;
  const reported = new Date(latest.at * 1000);
  return (
    <section className="panel" lang={locale}>
      <h3>
        {guild.guild} · {guild.server}
      </h3>
      <p>
        {t("lastReporter")}{" "}
        <Link to="/characters/$id" params={{ id: String(latest.character_id) }}>
          {latest.character}
        </Link>{" · "}
        <time dateTime={reported.toISOString()}>{reported.toLocaleString(locale)}</time>
      </p>
      {guild.observers.length > 1 && (
        <label>
          {t("observedBy")}{" "}
          <select
            value={selected ?? ""}
            onChange={(e) =>
              choose(e.target.value ? Number(e.target.value) : null)
            }
          >
            <option value="">{t("latestObserver")}</option>
            {guild.observers.map((o) => (
              <option key={o.character_id} value={o.character_id}>
                {o.character}
              </option>
            ))}
          </select>
        </label>
      )}
      <p>
        {t("firstSeen", { character: sample.character, time: new Date(sample.changed_at * 1000).toLocaleString(locale) })}
      </p>
      {!sample.available && (
        <p role="status">
          {t("stale")}
        </p>
      )}
      <p>
        {t("gold")}{" "}
        {sample.contents.gold === undefined
          ? t("unavailable")
          : sample.contents.gold.toLocaleString(locale)}{" · "}
        {t("occupied", { used: sample.contents.items.length.toLocaleString(locale), capacity: sample.contents.size.toLocaleString(locale) })}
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
        <p>{t("empty")}</p>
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
  const locale = useLocale();
  const t = useCopy(guildStorageCopy);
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
      <h2 lang={locale}>{t("observations")}</h2>
      {query.isError ? (
        <p role="alert"><RequestErrorText error={query.error} /></p>
      ) : !query.data ? (
        <p role="status" lang={locale}>{t("loadingGuild")}</p>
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
          <p lang={locale}>{t("neverObserved")}</p>
          {fallback}
        </>
      )}
    </>
  );
}
