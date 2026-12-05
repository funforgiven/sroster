import { useEffect, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { Button } from "./components/ui/button";
import { DivergingBarChart } from "./components/charts";
import { readableQueryData, api } from "./lib/api";
import { goldAmount as amount, goldComponents, type GoldComponents } from "./lib/gold";
import { formatHistoryDay } from "./lib/history-day";
import { goldHistoryCopy } from "./lib/history-measurement-copy";
import { useLiveView, type GoldHistoryFilter } from "./lib/live-views";
import { useCopy, useLocale } from "./lib/locale";
import { useRosterOrganization } from "./lib/roster-organization";
import { RequestErrorText } from "./request-error-text";
import { CharacterRowGroups } from "./roster-character-choices";

type Summary = {
  today: number | null;
  yesterday: number | null;
  average_per_day: number | null;
  total: number | null;
};
type GoldHistory = {
  summary: Summary;
  characters: { id: number; server: string; name: string; summary: Summary }[];
  days: {
    date: string;
    change: number | null;
    measured_characters: number;
    partial_baselines: number;
    components: GoldComponents | null;
  }[];
};

const measures = {
  selected: {
    label: "savedComponents",
    title: "goldChange",
    description: "savedExplanation",
  },
  carried: {
    label: "carriedGold",
    title: "carriedChange",
    description: "carriedExplanation",
  },
  adjusted: {
    label: "adjustStorage",
    title: "adjustedChange",
    description: "adjustedExplanation",
  },
} as const;
type Basis = GoldHistoryFilter["basis"];

function GoldByDay({ days }: Pick<GoldHistory, "days">) {
  const locale = useLocale();
  const t = useCopy(goldHistoryCopy);
  return (
    <section className="panel stack">
      <h2>{t("byDay")}</h2>
      <DivergingBarChart
        items={days}
        valueOf={(day) => day.change}
        formatDay={(date) => formatHistoryDay(date, locale)}
        formatValue={(value) => amount(value, locale)}
        tooltipMeta={(day) => {
          const parts = [`${t("measured")}: ${day.measured_characters.toLocaleString(locale)}`];
          if (day.partial_baselines > 0) {
            parts.push(`${t("partial")}: ${day.partial_baselines.toLocaleString(locale)}`);
          }
          return parts.join(" · ");
        }}
        locale={locale}
        ariaLabel={t("dailyChanges")}
      />
      <details>
        <summary>{t("dailyAmounts")}</summary>
        <div className="table-scroll">
          <table>
            <thead>
              <tr>
                <th scope="col">{t("date")}</th>
                <th scope="col" className="num">{t("change")}</th>
                <th scope="col" className="num">{t("measured")}</th>
                <th scope="col" className="num">{t("partial")}</th>
              </tr>
            </thead>
            <tbody>
              {days.map((d) => (
                <tr key={d.date}>
                  <td className="nowrap"><time dateTime={d.date}>{formatHistoryDay(d.date, locale)}</time></td>
                  <td className="num">{amount(d.change, locale)}</td>
                  <td className="num">{d.measured_characters.toLocaleString(locale)}</td>
                  <td className="num">{d.partial_baselines.toLocaleString(locale)}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </details>
    </section>
  );
}

export default function GoldHistoryView({ character }: { character?: number }) {
  const locale = useLocale();
  const t = useCopy(goldHistoryCopy);
  const timezone = Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC";
  const [basis, setBasis] = useState<Basis>("selected");
  const [period, setPeriod] = useState(30);
  const [group, setGroup] = useState("");
  const [start, setStart] = useState("00:00");
  const [draftStart, setDraftStart] = useState(start);
  const { query: org, scope } = useRosterOrganization(character === undefined);
  const organization = readableQueryData(org);
  const groups = organization?.groups ?? [];
  const groupError = character === undefined && !organization ? org.error : null;
  const activeGroup = character === undefined && groups.some((saved) => saved.id === group) ? group : "";
  useEffect(() => {
    if (character === undefined && org.isSuccess && group && !activeGroup) setGroup("");
  }, [activeGroup, character, group, org.isSuccess]);
  const params = new URLSearchParams({
    timezone,
    days: String(period),
    basis,
    start,
  });
  if (character !== undefined) params.set("character", String(character));
  else if (activeGroup) params.set("group", activeGroup);
  const enabled = scope !== null && (character === undefined
    ? group === "" || !!organization : Number.isSafeInteger(character) && character > 0);
  const queryKey = ["gold-history", scope, timezone, period, start, activeGroup, basis, character];
  const live = useLiveView({
    topic: "gold_history",
    filter: { timezone, days: period, basis, start, character: character ?? null, group: activeGroup || null },
  }, queryKey, enabled);
  const result = useQuery({
    meta: { characterAccess: true },
    queryKey,
    queryFn: ({ signal }) => api<GoldHistory>("/api/history/gold?" + params, { signal }),
    enabled: (query) => enabled && (!live || query.state.data === undefined),
    refetchInterval: enabled && !live ? 15000 : false,
  });
  const data = enabled ? readableQueryData(result) : undefined;
  const today = data?.days.at(-1)?.components;
  const fields: [keyof Summary, string][] = [
    ["today", t("todaySoFar")],
    ["yesterday", t("yesterday")],
    ["average_per_day", t("completedAverage")],
    ["total", t("days", { count: period.toLocaleString(locale) })],
  ];
  return (
    <>
      <div className="filter-bar">
        <label>
          {t("measure")}{" "}
          <select value={basis} onChange={(e) => setBasis(e.target.value as Basis)}>
            {Object.entries(measures).map(([key, measure]) => (
              <option key={key} value={key}>{t(measure.label)}</option>
            ))}
          </select>
        </label>
        <label>
          {t("period")}{" "}
          <select
            value={period}
            onChange={(e) => setPeriod(Number(e.target.value))}
          >
            {[7, 14, 30].map((n) => (
              <option value={n} key={n}>
                {t("days", { count: n.toLocaleString(locale) })}
              </option>
            ))}
          </select>
        </label>
        {character === undefined ? (
          <>
            <label>
              {t("rosterGroup")}{" "}
              <select value={activeGroup} disabled={!organization} onChange={(e) => setGroup(e.target.value)}>
                <option value="">{t("allIncluded")}</option>
                {groups.map((g) => (
                  <option value={g.id} key={g.id}>{g.name}</option>
                ))}
              </select>
            </label>
            <Link to="/preferences" search={{ section: "features" }}>{t("goldPreferences")}</Link>
          </>
        ) : (
          <Link to="/history" search={{ view: "gold" }}>{t("showRosterGold")}</Link>
        )}
        <form
          className="actions"
          onSubmit={(e) => {
            e.preventDefault();
            setStart(draftStart);
          }}
        >
          <label>
            {t("dayStarts")}{" "}
            <input
              type="text"
              required
              pattern="([01][0-9]|2[0-3]):[0-5][0-9]"
              maxLength={5}
              size={5}
              style={{ width: "5.2rem" }}
              placeholder="HH:MM"
              title={t("clockFormat")}
              value={draftStart}
              onChange={(e) => setDraftStart(e.target.value)}
            />
          </label>
          <Button
            type="submit"
            variant="outline"
            disabled={start === draftStart}
          >
            {t("applyStart")}
          </Button>
        </form>
        <small className="muted">
          {start} · {timezone}
        </small>
      </div>
      {groupError && <p role="alert"><RequestErrorText error={groupError} /></p>}
      {enabled && !data && result.error ? (
        <p role="alert"><RequestErrorText error={result.error} /></p>
      ) : !data ? (
        (!group || !groupError) && <p role="status">{t("loadingGold")}</p>
      ) : (
        <>
          <section className="panel">
            <h2>
              {character !== undefined && data.characters[0] && `${data.characters[0].name} · `}
              {t(measures[basis].title)}
            </h2>
            <dl className="gold-summary">
              {fields.map(([key, label]) => (
                <div key={key}>
                  <dt>{label}</dt>
                  <dd>{amount(data.summary[key], locale)}</dd>
                </div>
              ))}
            </dl>
            <p>
              {t(measures[basis].description)} {t("missingBaseline")}
            </p>
            {basis === "selected" && today && (
              <dl className="gold-summary" aria-label={t("observedComponents")}>
                {goldComponents.filter((key) => Object.hasOwn(today, key)).map((key) => (
                  <div key={key}>
                    <dt>{t(key)}</dt>
                    <dd>{amount(today[key], locale)}</dd>
                  </div>
                ))}
              </dl>
            )}
          </section>
          <GoldByDay days={data.days} />
          <section className="panel">
            <h2>{t("byCharacter")}</h2>
            {data.characters.length ? (
              <div className="table-scroll">
                <table>
                  <thead>
                    <tr>
                      <th scope="col">{t("character")}</th>
                      {fields.map(([key, label]) => (
                        <th key={key} scope="col">{label}</th>
                      ))}
                    </tr>
                  </thead>
                  <CharacterRowGroups characters={data.characters} columns={fields.length + 1} render={(c) => (
                      <tr key={c.id}>
                        <td>
                          <Link
                            to="/characters/$id"
                            params={{ id: String(c.id) }}
                          >
                            {c.name}
                          </Link>
                          <br />
                          <small>{c.server}</small>
                        </td>
                        {fields.map(([key]) => (
                          <td key={key}>{amount(c.summary[key], locale)}</td>
                        ))}
                      </tr>
                  )} />
                </table>
              </div>
            ) : (
              <p>{t("noCharacters")}</p>
            )}
          </section>
        </>
      )}
    </>
  );
}
