import { useRef, useState } from "react";
import { Dialog } from "@base-ui/react/dialog";
import { useQuery } from "@tanstack/react-query";
import { TimeSeriesChart } from "./components/charts";
import { Button } from "./components/ui/button";
import { api, readableQueryData } from "./lib/api";
import { deathRecapCopy, recapAge, recapMonsterLabels, recapThreatHint } from "./lib/death-recap-copy";
import { eventDetailCopy } from "./lib/history-copy";
import { useCopy, useLocale } from "./lib/locale";
import { useSession } from "./lib/session";
import { RequestErrorText } from "./request-error-text";

type Hit = {
  before_ms: number;
  attacker: { name: string | null; model: number | null; kind: "player" | "monster"; native_rank: number | null } | null;
  skill: number;
  skill_name: string | null;
  damage: number;
  fatal: boolean;
};
type Recap = {
  hits: Hit[];
  hp: { before_ms: number; hp: number; max: number | null }[];
  buffs: { id: number; name: string | null }[] | null;
  fatal_pvp?: number;
  potions?: {
    covered: boolean;
    uses: { before_ms: number; model: number; kind: keyof typeof potionLabels; name: string | null }[];
  };
};

const windowSeconds = 30;
const maxHealthSampleGapMs = 1000;
const potionLabels = { hp: "hpPotion", mp: "mpPotion", vigor: "vigorPotion" } as const;

export function DeathRecapDialog({ event, character }: { event: number; character: string }) {
  const locale = useLocale();
  const t = useCopy(deathRecapCopy);
  const [open, setOpen] = useState(false);
  const trigger = useRef<HTMLButtonElement>(null);
  return <Dialog.Root open={open} onOpenChange={setOpen}>
    <Dialog.Trigger render={<Button variant="outline" ref={trigger} />} aria-label={t("recapFor", { name: character })}>
      {t("title")}
    </Dialog.Trigger>
    <Dialog.Portal>
      <Dialog.Backdrop className="pin-backdrop" />
      <Dialog.Popup className="panel pin-dialog death-recap-dialog stack" lang={locale}
        finalFocus={() => trigger.current ?? document.getElementById("dashboard-content")}>
        <Dialog.Title>{t("recapFor", { name: character })}</Dialog.Title>
        <Dialog.Description className="muted">{t("description", { seconds: windowSeconds.toLocaleString(locale) })}</Dialog.Description>
        {open && <DeathRecapDetail event={event} />}
        <div className="actions">
          <Dialog.Close render={<Button variant="outline" />}>{t("close")}</Dialog.Close>
        </div>
      </Dialog.Popup>
    </Dialog.Portal>
  </Dialog.Root>;
}

function DeathRecapDetail({ event }: { event: number }) {
  const locale = useLocale();
  const t = useCopy(deathRecapCopy);
  const detail = useCopy(eventDetailCopy);
  const scope = useSession().data?.cache_scope ?? null;
  const recap = useQuery({
    queryKey: ["death-recap", scope, event],
    meta: { characterAccess: true },
    queryFn: ({ signal }) => api<Recap>(`/api/history/deaths/${event}/recap`, { signal, cacheScope: scope }),
    enabled: scope !== null,
  });
  const data = readableQueryData(recap);
  if (!data && recap.isError) return <p role="alert"><RequestErrorText error={recap.error} /></p>;
  if (scope === null || !data) return <p role="status">{t("loading")}</p>;

  const { hits, hp, buffs, potions, fatal_pvp } = data;
  const threat = recapThreatHint(hits, fatal_pvp);
  const samples = hp.map((sample) => ({ at: -sample.before_ms, hp: sample.hp, max: sample.max }));
  return <>
    {threat && <p>{t(threat)}</p>}
    <TimeSeriesChart title={t("hp")} ariaLabel={t("hp")} locale={locale} items={samples}
      formatTime={(at) => recapAge(-at, locale)}
      timeWindow={{ start: -windowSeconds * 1000, end: 0, maxSampleGap: maxHealthSampleGapMs,
        formatTick: (at) => t("seconds", { seconds: (at / 1000).toLocaleString(locale) }) }}
      series={[{ key: "hp", label: t("hp"), color: "var(--chart-1)", value: (sample) => sample.hp,
        format: (value) => value?.toLocaleString(locale) ?? "—" }]}
      tooltipNote={(sample) => sample.max === null ? null
        : t("maximumHealth", { health: sample.max.toLocaleString(locale) })}
      emptyMessage={t("noHealth")} scaleOptions={{ zeroFloor: true, integer: true }} />
    <section className="stack">
      <h2>{t("hits")}</h2>
      {hits.length ? <div className="table-scroll" tabIndex={0} role="region" aria-label={t("hits")}>
        <table>
          <thead><tr>
            <th scope="col">{t("time")}</th>
            <th scope="col">{t("attacker")}</th>
            <th scope="col">{t("skill")}</th>
            <th scope="col">{t("damage")}</th>
          </tr></thead>
          <tbody>{hits.map((hit, i) => <tr key={i}>
            <td>{recapAge(hit.before_ms, locale)}</td>
            <td>
              {hit.attacker?.name ?? (hit.attacker?.model == null
                ? t("unknown") : detail("model", { number: String(hit.attacker.model) }))}
              {(hit.attacker?.kind === "player"
                ? [t("player")] : recapMonsterLabels(hit.attacker?.native_rank ?? null, locale)).map((label) => (
                <span key={label}> <span className="badge">{label}</span></span>
              ))}
            </td>
            <td>{hit.skill_name ?? t("skillId", { id: String(hit.skill) })}</td>
            <td>{hit.damage.toLocaleString(locale)}{hit.fatal && <> <span className="badge" data-tone="danger">{t("fatal")}</span></>}</td>
          </tr>)}</tbody>
        </table>
      </div> : <p className="muted">{t("noHits")}</p>}
    </section>
    <section className="stack">
      <h2>{t("potions")}</h2>
      {potions?.uses.length ? <ul className="divided-list">{potions.uses.map((potion, index) => (
        <li key={index} className="row">
          <span>{potion.name ?? detail("model", { number: String(potion.model) })}{" "}
            <span className="badge">{t(potionLabels[potion.kind])}</span></span>
          <small className="muted">{recapAge(potion.before_ms, locale)}</small>
        </li>
      ))}</ul> : <p className="muted">{t(potions?.covered ? "noPotions" : "potionsUnavailable")}</p>}
    </section>
    <section className="stack">
      <h2>{t("buffs")}</h2>
      {buffs?.length ? <ul className="divided-list">{buffs.map(({ id, name }) => (
        <li key={id}>{name ?? t("skillId", { id: String(id) })}</li>
      ))}</ul>
        : <p className="muted">{t(buffs == null ? "buffsUnavailable" : "noBuffs")}</p>}
    </section>
  </>;
}
