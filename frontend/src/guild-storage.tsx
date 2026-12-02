import { useEffect, useState, type ReactNode } from "react";
import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { api, type Item } from "./lib/api";
import { guildStorageCopy } from "./lib/history-measurement-copy";
import { useLiveView } from "./lib/live-views";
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
type GuildStorageResult = { guilds: Guild[] };
type ObserverChoice = { id: number; server: string; guild: string };

function matchesObserver(guild: Guild, choice: ObserverChoice) {
  return guild.server === choice.server && guild.guild === choice.guild &&
    guild.observers.some((observer) => observer.character_id === choice.id);
}

function GuildStore({ guild, selected, choose }: {
  guild: Guild;
  selected: number | null;
  choose: (id: number | null) => void;
}) {
  const locale = useLocale();
  const t = useCopy(guildStorageCopy);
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
  const [selected, setSelected] = useState<ObserverChoice[]>([]);
  const key = ["guild-storage", character ?? "all"];
  const live = useLiveView({ topic: "guild_storage", character: character ? Number(character) : null,
    same_guild: Boolean(character) }, key, true);
  const query = useQuery<GuildStorageResult>({
    queryKey: key,
    enabled: (query) => !live || query.state.data === undefined,
    meta: { characterAccess: true },
    queryFn: ({ signal }) =>
      api<GuildStorageResult>(
        "/api/history/guild-storage" +
          (character ? "?" + new URLSearchParams({ character, same_guild: "true" }) : ""),
        { signal },
      ),
    refetchInterval: live ? false : 10000,
  });
  useEffect(() => {
    const guilds = query.data?.guilds;
    if (!guilds) return;
    setSelected((current) => {
      const next = current.filter((choice) => guilds.some((guild) => matchesObserver(guild, choice)));
      return next.length === current.length ? current : next;
    });
  }, [query.data]);

  function choose(guild: Guild, id: number | null) {
    setSelected((current) => {
      const next = current.filter((choice) => !matchesObserver(guild, choice));
      if (id !== null) next.push({ id, server: guild.server, guild: guild.guild });
      return next;
    });
  }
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
            selected={selected.find((choice) => matchesObserver(g, choice))?.id ?? null}
            choose={(id) => choose(g, id)}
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
