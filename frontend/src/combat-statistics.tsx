import { useQuery } from "@tanstack/react-query";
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
};

export default function CombatStatistics({ character }: { character: Character }) {
  const locale = useLocale();
  const t = useCopy(combatCopy);
  const scope = useSession().data?.cache_scope ?? null;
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
  const seconds = new Intl.NumberFormat(locale, { style: "unit", unit: "second", maximumFractionDigits: 2 });
  return <section className="stack" aria-label={t("directDamage")}>
    <dl className="kpi-grid">
      <div className="kpi"><dt className="kpi-label">{t("directDamage")}</dt><dd className="kpi-value">{numbers.format(reading.damage)}</dd></div>
      <div className="kpi"><dt className="kpi-label">{t("hits")}</dt><dd className="kpi-value">{numbers.format(reading.hits)}</dd></div>
    </dl>
    {reading.encounters.length > 0 ? <div className="data-card">
      <div className="table-scroll">
        <table aria-label={t("encounters")}>
          <thead><tr>{(["monster", "hits", "damage", "hitSpan", "state"] as const).map((label) => <th key={label} scope="col">{t(label)}</th>)}</tr></thead>
          <tbody>{[...reading.encounters].reverse().map((row) => <tr key={row.id}>
            <th scope="row">{row.name ?? t("monsterModel", { model: String(row.model) })}</th>
            <td>{numbers.format(row.hits)}</td>
            <td>{numbers.format(row.damage)}</td>
            <td>{seconds.format((row.last_hit_ms - row.first_hit_ms) / 1000)}</td>
            <td>{t(row.outcome ?? "observed")}</td>
          </tr>)}</tbody>
        </table>
      </div>
    </div> : <p>{t(reading.hits ? "noEncounters" : "empty")}</p>}
    {(reading.unmatched_hits > 0 || reading.omitted_hits > 0) && <p className="muted">{t("coverage", {
      unmatched: numbers.format(reading.unmatched_hits), omitted: numbers.format(reading.omitted_hits),
    })}</p>}
  </section>;
}
