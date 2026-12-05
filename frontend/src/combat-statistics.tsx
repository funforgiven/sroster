import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { Button } from "./components/ui/button";
import { readableQueryData, api, type Character } from "./lib/api";
import { combatCopy, combatModelLabel, combatTargetHealth } from "./lib/combat-copy";
import { useLiveView } from "./lib/live-views";
import { useCopy, useLocale } from "./lib/locale";
import { useSession } from "./lib/session";
import { RequestErrorText } from "./request-error-text";

type Encounter = {
  id: number;
  model: number;
  name: string | null;
  hits: number;
  damage: number;
  first_hit_ms: number;
  last_hit_ms: number;
  end_ms: number | null;
  outcome: "fatal_hit" | "despawned" | "left_view" | "model_changed" | "scene_changed" | "login_changed" | null;
};

type CombatSnapshot = {
  enabled: boolean;
  reported_at: number;
  reading: {
    hits: number; damage: number; unmatched_hits: number; omitted_hits: number; encounters: Encounter[];
    hit_metrics?: { highest_hit: number; critical_hits: number; blocked_attacks: number };
    direct_dps?: { average: number | null; last_10_seconds: number | null };
    target?: TargetObservation;
  } | null;
  archive?: ArchivePosition | null;
};

type TargetObservation = { state: "none" }
  | { state: "monster"; model: number; name: string | null; hp: number | null; max_hp: number | null };

type ArchivePosition = { run: string; head: number | null; revision?: number; recent?: Encounter[] };
type ArchiveSelection = { run: string; kind: "encounters" | "monsters"; pages: number[] };
type ArchivePage = { run: string; rows: Encounter[]; next_before: number | null };
type MonsterTotal = { model: number; name: string | null; encounters: number; hits: number; damage: number };
type MonsterPage = { run: string; rows: MonsterTotal[]; next_after: number | null };

function EncounterTable({ rows, label }: {
  rows: Encounter[];
  label?: string;
}) {
  const t = useCopy(combatCopy);
  const locale = useLocale();
  const numbers = new Intl.NumberFormat(locale);
  const seconds = new Intl.NumberFormat(locale, { style: "unit", unit: "second", maximumFractionDigits: 2 });
  return <div className="data-card">
    <div className="table-scroll" tabIndex={0} role="region" aria-label={label ?? t("encounters")}>
      <table>
        <thead><tr>{(["monster", "hits", "damage", "hitSpan", "state"] as const).map((label) => <th key={label} scope="col">{t(label)}</th>)}</tr></thead>
        <tbody>{rows.map((row) => <tr key={row.id}>
          <th scope="row">{combatModelLabel(row.name, row.model, locale)}</th>
          <td>{numbers.format(row.hits)}</td>
          <td>{numbers.format(row.damage)}</td>
          <td>{seconds.format((row.last_hit_ms - row.first_hit_ms) / 1000)}</td>
          <td>{t(row.outcome ?? "observed")}</td>
        </tr>)}</tbody>
      </table>
    </div>
  </div>;
}

function MonsterTable({ rows }: { rows: MonsterTotal[] }) {
  const t = useCopy(combatCopy);
  const locale = useLocale();
  const numbers = new Intl.NumberFormat(locale);
  return <div className="data-card">
    <div className="table-scroll" tabIndex={0} role="region" aria-label={t("monsterTotals")}>
      <table>
        <thead><tr>{(["monster", "completedFights", "hits", "damage"] as const).map((key) => <th key={key} scope="col">{t(key)}</th>)}</tr></thead>
        <tbody>{rows.map((row) => <tr key={row.model}>
          <th scope="row">{combatModelLabel(row.name, row.model, locale)}
            {row.name && <small className="muted">{" · "}{row.model}</small>}
          </th>
          <td>{numbers.format(row.encounters)}</td>
          <td>{numbers.format(row.hits)}</td>
          <td>{numbers.format(row.damage)}</td>
        </tr>)}</tbody>
      </table>
    </div>
  </div>;
}

function SelectedMonster({ target }: { target: TargetObservation }) {
  const locale = useLocale();
  const t = useCopy(combatCopy);
  if (target.state === "none") return <p className="muted">{t("noSelectedMonster")}</p>;
  const { name, model, hp, max_hp } = target;
  const health = combatTargetHealth(hp, max_hp, locale);
  return <section className="panel stack">
    <h2 className="card-label">{t("selectedMonster")}</h2>
    <strong>{combatModelLabel(name, model, locale)}</strong>
    {hp !== null && max_hp !== null ? <div className="stat-meter" data-kind="hp">
      <span className="stat-meter-fill" style={{ width: `${100 * hp / max_hp}%` }} aria-hidden="true" />
      <span className="stat-meter-text">{health}</span>
    </div> : <div className="muted">{health}</div>}
  </section>;
}

function CompletedCombat({ character, scope, archive, selection, onPage }: {
  character: number;
  scope: string;
  archive: ArchivePosition;
  selection: ArchiveSelection;
  onPage: (selection: ArchiveSelection) => void;
}) {
  const t = useCopy(combatCopy);
  const cursor = selection.pages.at(-1);
  const kind = selection.kind;
  const pageKey = ["combat-history", scope, character, archive.run, kind, cursor ?? null] as const;
  const revision = archive.revision ?? (kind === "monsters" || cursor === undefined ? archive.head : null);
  const result = useQuery({
    queryKey: [...pageKey, revision],
    queryFn: async ({ signal }) => {
      const query = new URLSearchParams({ run: archive.run });
      if (kind === "monsters") {
        if (cursor !== undefined) query.set("after", String(cursor));
        const page = await api<MonsterPage>(`/api/characters/${character}/combat/monsters?${query}`, { signal });
        return { kind: "monsters" as const, run: page.run, rows: page.rows, next: page.next_after };
      }
      if (cursor !== undefined) query.set("before", String(cursor));
      const page = await api<ArchivePage>(`/api/characters/${character}/combat/encounters?${query}`, { signal });
      return { kind: "encounters" as const, run: page.run, rows: page.rows, next: page.next_before };
    },
    meta: { characterAccess: true },
    placeholderData: (previous, query) => pageKey.every((part, index) => query?.queryKey[index] === part) ? previous : undefined,
    staleTime: Infinity,
    gcTime: 0,
  });
  const data = readableQueryData(result);
  const page = data?.run === archive.run && data.kind === kind ? data : undefined;
  return <div className="stack">
    {!page && result.error ? <p role="alert"><RequestErrorText error={result.error} /></p>
      : !page ? <p role="status">{t("loading")}</p>
        : page.rows.length === 0 ? <p>{t(page.kind === "monsters" ? "noMonsterTotals" : "noCompletedEncounters")}</p>
          : page.kind === "monsters" ? <MonsterTable rows={page.rows} />
            : <EncounterTable rows={page.rows} label={t("encounterHistory")} />}
    {(cursor !== undefined || page?.next != null) && <div className="actions">
      <Button variant="outline" type="button" disabled={cursor === undefined}
        onClick={() => onPage({ ...selection, pages: selection.pages.slice(0, -1) })}>{t(kind === "monsters" ? "previous" : "newer")}</Button>
      <Button variant="outline" type="button" disabled={page?.next == null}
        onClick={() => {
          if (page?.next != null) onPage({ ...selection, pages: [...selection.pages, page.next] });
        }}>{t(kind === "monsters" ? "next" : "older")}</Button>
    </div>}
  </div>;
}

export function useCurrentCombat(character: Character) {
  const scope = useSession().data?.cache_scope ?? null;
  const queryKey = ["combat", scope, character.id] as const;
  const live = useLiveView({ topic: "combat", character: character.id }, queryKey, !!scope, { cacheNull: true });
  const result = useQuery({
    queryKey,
    enabled: !!scope && !live,
    queryFn: ({ signal }) => api<CombatSnapshot | null>(`/api/characters/${character.id}/combat`, { signal }),
    meta: { characterAccess: true },
    refetchInterval: live ? false : 2000,
    gcTime: 0,
  });
  const snapshot = readableQueryData(result);
  const reading = snapshot && snapshot.reported_at === character.reported_at && character.online
    ? snapshot.reading : null;
  return { scope, error: result.error, snapshot, reading };
}

function CombatMetrics({ reading }: { reading: NonNullable<CombatSnapshot["reading"]> }) {
  const locale = useLocale();
  const t = useCopy(combatCopy);
  const numbers = new Intl.NumberFormat(locale, { maximumFractionDigits: 1 });
  const metrics: ["directDamage" | "hits" | "highestHit" | "criticalHits" | "blockedAttacks"
    | "averageDirectDps" | "recentDirectDps", number | null][] = [
    ["directDamage", reading.damage], ["hits", reading.hits],
  ];
  const hitMetrics = reading.hit_metrics;
  const directDps = reading.direct_dps;
  if (directDps) metrics.unshift(["averageDirectDps", directDps.average], ["recentDirectDps", directDps.last_10_seconds]);
  if (hitMetrics) metrics.push(["highestHit", hitMetrics.highest_hit], ["criticalHits", hitMetrics.critical_hits],
    ["blockedAttacks", hitMetrics.blocked_attacks]);
  return <>
    <dl className="kpi-grid">
      {metrics.map(([key, value]) => <div key={key} className="kpi">
        <dt className="kpi-label">{t(key)}</dt><dd className="kpi-value">{value === null ? t("measuringDirectDps") : numbers.format(value)}</dd>
      </div>)}
    </dl>
    {reading.target && <SelectedMonster target={reading.target} />}
  </>;
}

export default function CombatStatistics({ character }: { character: Character }) {
  const locale = useLocale();
  const t = useCopy(combatCopy);
  const [selection, setSelection] = useState<ArchiveSelection | null>(null);
  const { scope, error, snapshot, reading } = useCurrentCombat(character);
  if (snapshot === undefined && error) return <p role="alert"><RequestErrorText error={error} /></p>;
  if (!snapshot) return snapshot === null ? null : <p role="status">{t("loading")}</p>;
  const archive = snapshot.archive;
  if (!reading && !archive) return <p role="status">{t(snapshot.enabled ? "awaiting" : "disabled")}</p>;

  const history = archive && selection?.run === archive.run && (selection.kind !== "monsters" || archive.recent !== undefined)
    ? selection : null;
  const archiveViews = archive?.recent ? ["encounters", "monsters"] as const : ["encounters"] as const;
  const active = archive?.recent && reading ? reading.encounters.filter((row) => row.outcome === null).reverse() : [];
  const numbers = new Intl.NumberFormat(locale);
  return <section className="stack" aria-label={t("combatStatistics")}>
    {reading ? <CombatMetrics reading={reading} /> : <p role="status">{t(archive?.head == null ? "awaiting" : "archiveOnly")}</p>}
    {archive && <div className="segmented" role="group" aria-label={t("encounterViews")}>
      <Button type="button" variant="ghost" aria-pressed={!history}
        onClick={() => setSelection(null)}>{t("recent")}</Button>
      {archiveViews.map((kind) =>
        <Button key={kind} type="button" variant="ghost" aria-pressed={history?.kind === kind}
          onClick={() => {
            if (history?.kind !== kind) setSelection({ run: archive.run, kind, pages: [] });
          }}>{t(kind === "encounters" ? "encounterHistory" : "monsterTotals")}</Button>)}
    </div>}
    {archive && history && scope
      ? <CompletedCombat character={character.id} scope={scope} archive={archive} selection={history} onPage={setSelection} />
      : archive?.recent ? <>
        {active.length > 0 && <section className="stack">
          <h2>{t("activeEncounters")}</h2><EncounterTable rows={active} label={t("activeEncounters")} />
        </section>}
        <section className="stack">
          <h2>{t("lastFights")}</h2>
          {archive.recent.length > 0 ? <EncounterTable rows={archive.recent} label={t("lastFights")} /> : <p>{t("noCompletedEncounters")}</p>}
        </section>
      </> : reading && (reading.encounters.length > 0 ? <EncounterTable rows={[...reading.encounters].reverse()} />
          : <p>{t(reading.hits ? "noEncounters" : "empty")}</p>)}
    {reading && (reading.unmatched_hits > 0 || reading.omitted_hits > 0) && <p className="muted">{t("coverage", {
      unmatched: numbers.format(reading.unmatched_hits), omitted: numbers.format(reading.omitted_hits),
    })}</p>}
  </section>;
}
