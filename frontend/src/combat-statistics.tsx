import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { Button } from "./components/ui/button";
import { api, type Character } from "./lib/api";
import { combatCopy } from "./lib/combat-copy";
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
  reading: { hits: number; damage: number; unmatched_hits: number; omitted_hits: number; encounters: Encounter[] } | null;
  archive?: ArchivePosition | null;
};

type ArchivePosition = { run: string; head: number | null };
type ArchiveSelection = { run: string; pages: number[] };
type ArchivePage = { run: string; rows: Encounter[]; next_before: number | null };

function EncounterTable({ rows, archived = false }: { rows: Encounter[]; archived?: boolean }) {
  const t = useCopy(combatCopy);
  const locale = useLocale();
  const numbers = new Intl.NumberFormat(locale);
  const seconds = new Intl.NumberFormat(locale, { style: "unit", unit: "second", maximumFractionDigits: 2 });
  return <div className="data-card">
    <div className="table-scroll">
      <table aria-label={t(archived ? "encounterHistory" : "encounters")}>
        <thead><tr>{(["monster", "hits", "damage", "hitSpan", "state"] as const).map((label) => <th key={label} scope="col">{t(label)}</th>)}</tr></thead>
        <tbody>{rows.map((row) => <tr key={row.id}>
          <th scope="row">{row.name ?? t("monsterModel", { model: String(row.model) })}</th>
          <td>{numbers.format(row.hits)}</td>
          <td>{numbers.format(row.damage)}</td>
          <td>{seconds.format((row.last_hit_ms - row.first_hit_ms) / 1000)}</td>
          <td>{t(row.outcome ?? "observed")}</td>
        </tr>)}</tbody>
      </table>
    </div>
  </div>;
}

function EncounterHistory({ character, scope, archive, selection, onPage }: {
  character: number;
  scope: string;
  archive: ArchivePosition;
  selection: ArchiveSelection;
  onPage: (selection: ArchiveSelection) => void;
}) {
  const t = useCopy(combatCopy);
  const before = selection.pages.at(-1);
  const pageKey = ["combat-encounters", scope, character, archive.run, before ?? null] as const;
  const result = useQuery({
    queryKey: [...pageKey, before === undefined ? archive.head : null],
    queryFn: ({ signal }) => {
      const query = new URLSearchParams({ run: archive.run });
      if (before !== undefined) query.set("before", String(before));
      return api<ArchivePage>(`/api/characters/${character}/combat/encounters?${query}`, { signal });
    },
    meta: { characterAccess: true },
    placeholderData: (previous, query) => pageKey.every((part, index) => query?.queryKey[index] === part) ? previous : undefined,
    staleTime: Infinity,
    gcTime: 0,
  });
  const page = result.data?.run === archive.run ? result.data : undefined;
  return <div className="stack">
    {result.error ? <p role="alert"><RequestErrorText error={result.error} /></p>
      : !page ? <p role="status">{t("loading")}</p>
        : page.rows.length === 0 ? <p>{t("noCompletedEncounters")}</p>
          : <EncounterTable rows={page.rows} archived />}
    {(before !== undefined || page?.next_before != null) && <div className="actions">
      <Button variant="outline" type="button" disabled={before === undefined}
        onClick={() => onPage({ ...selection, pages: selection.pages.slice(0, -1) })}>{t("newer")}</Button>
      <Button variant="outline" type="button" disabled={page?.next_before == null}
        onClick={() => {
          if (page?.next_before != null) onPage({ ...selection, pages: [...selection.pages, page.next_before] });
        }}>{t("older")}</Button>
    </div>}
  </div>;
}

export default function CombatStatistics({ character }: { character: Character }) {
  const locale = useLocale();
  const t = useCopy(combatCopy);
  const scope = useSession().data?.cache_scope ?? null;
  const [selection, setSelection] = useState<ArchiveSelection | null>(null);
  const queryKey = ["combat", scope, character.id] as const;
  const live = useLiveView({ topic: "combat", character: character.id }, queryKey, !!scope, { cacheNull: true });
  const result = useQuery({
    queryKey,
    enabled: !!scope,
    queryFn: ({ signal }) => api<CombatSnapshot | null>(`/api/characters/${character.id}/combat`, { signal }),
    meta: { characterAccess: true },
    refetchInterval: live ? false : 2000,
    gcTime: 0,
  });
  if (result.error) return <p role="alert"><RequestErrorText error={result.error} /></p>;
  const snapshot = result.data;
  if (!snapshot) return snapshot === null ? null : <p role="status">{t("loading")}</p>;
  const reading = snapshot.reported_at === character.reported_at && character.online ? snapshot.reading : null;
  if (!reading) return <p role="status">{t(snapshot.enabled ? "awaiting" : "disabled")}</p>;

  const numbers = new Intl.NumberFormat(locale);
  const archive = snapshot.archive;
  const history = archive && selection?.run === archive.run ? selection : null;
  return <section className="stack" aria-label={t("directDamage")}>
    <dl className="kpi-grid">
      <div className="kpi"><dt className="kpi-label">{t("directDamage")}</dt><dd className="kpi-value">{numbers.format(reading.damage)}</dd></div>
      <div className="kpi"><dt className="kpi-label">{t("hits")}</dt><dd className="kpi-value">{numbers.format(reading.hits)}</dd></div>
    </dl>
    {archive && <div className="segmented" role="group" aria-label={t("encounters")}>
      <Button type="button" variant={!history ? "default" : "outline"} aria-pressed={!history}
        onClick={() => setSelection(null)}>{t("recent")}</Button>
      <Button type="button" variant={history ? "default" : "outline"} aria-pressed={!!history}
        onClick={() => {
          if (!history) setSelection({ run: archive.run, pages: [] });
        }}>{t("encounterHistory")}</Button>
    </div>}
    {archive && history && scope
      ? <EncounterHistory character={character.id} scope={scope} archive={archive} selection={history} onPage={setSelection} />
      : reading.encounters.length > 0 ? <EncounterTable rows={[...reading.encounters].reverse()} />
        : <p>{t(reading.hits ? "noEncounters" : "empty")}</p>}
    {(reading.unmatched_hits > 0 || reading.omitted_hits > 0) && <p className="muted">{t("coverage", {
      unmatched: numbers.format(reading.unmatched_hits), omitted: numbers.format(reading.omitted_hits),
    })}</p>}
  </section>;
}
