import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { Button } from "./components/ui/button";
import { api } from "./lib/api";
import { goldAmount as amount, goldComponents, type GoldComponents } from "./lib/gold";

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
    label: "Saved gold components",
    title: "Gold change",
    description: "Uses the saved gold components. Confirmed personal deposits are added back.",
  },
  carried: {
    label: "Carried gold",
    title: "Carried gold change",
    description: "Five-minute observations include money moved into and out of storage.",
  },
  adjusted: {
    label: "Adjust for confirmed deposits",
    title: "Deposit-adjusted gold change",
    description: "Five-minute observations add back confirmed personal deposits. Withdrawals, guild transfers and unconfirmed deposits still affect this measure.",
  },
} as const;
type Basis = keyof typeof measures;

function GoldByDay({ days }: Pick<GoldHistory, "days">) {
  const maximum = Math.max(1, ...days.map((d) => Math.abs(d.change ?? 0)));
  return (
    <section className="panel">
      <h2>Gold by day</h2>
      <figure aria-label="Daily gold changes" className="gold-chart">
        {days.map((d) => (
          <div
            className="gold-chart-day"
            key={d.date}
            title={d.date + " · " + amount(d.change)}
          >
            {d.change !== null && (
              <span
                className={d.change < 0 ? "spend" : "gain"}
                style={{
                  height:
                    Math.max(1, (Math.abs(d.change) / maximum) * 49) + "%",
                }}
              />
            )}
          </div>
        ))}
      </figure>
      <div className="gold-axis">
        <span>{days[0].date}</span>
        <span>{days[days.length - 1].date}</span>
      </div>
      <details>
        <summary>Daily amounts and coverage</summary>
        <div className="table-scroll">
          <table>
            <thead>
              <tr>
                <th>Date</th>
                <th>Change</th>
                <th>Characters measured</th>
                <th>Started within day</th>
              </tr>
            </thead>
            <tbody>
              {days.map((d) => (
                <tr key={d.date}>
                  <td>{d.date}</td>
                  <td>{amount(d.change)}</td>
                  <td>{d.measured_characters}</td>
                  <td>{d.partial_baselines}</td>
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
  const timezone = Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC";
  const [basis, setBasis] = useState<Basis>("selected");
  const [period, setPeriod] = useState(30);
  const [group, setGroup] = useState("");
  const [start, setStart] = useState("00:00");
  const [draftStart, setDraftStart] = useState(start);
  const org = useQuery({
    meta: { characterAccess: true },
    enabled: character === undefined,
    queryKey: ["roster-organization"],
    queryFn: () =>
      api<{ groups: { id: string; name: string }[] }>(
        "/api/roster/organization",
      ),
  });
  const params = new URLSearchParams({
    timezone,
    days: String(period),
    basis,
    start,
  });
  const activeGroup = org.data?.groups.some((g) => g.id === group) ? group : "";
  if (character !== undefined) params.set("character", String(character));
  else if (activeGroup) params.set("group", activeGroup);
  const result = useQuery({
    meta: { characterAccess: true },
    queryKey: ["gold-history", timezone, period, start, activeGroup, basis, character],
    queryFn: () => api<GoldHistory>("/api/history/gold?" + params),
    refetchInterval: 15000,
  });
  const data = result.data;
  const today = data?.days.at(-1)?.components;
  const fields: [keyof Summary, string][] = [
    ["today", "Today so far"],
    ["yesterday", "Yesterday"],
    ["average_per_day", "Average per completed day"],
    ["total", period + " days"],
  ];
  return (
    <>
      <div className="panel actions">
        <label>
          Gold measure{" "}
          <select value={basis} onChange={(e) => setBasis(e.target.value as Basis)}>
            {Object.entries(measures).map(([key, measure]) => (
              <option key={key} value={key}>{measure.label}</option>
            ))}
          </select>
        </label>
        <label>
          Period{" "}
          <select
            value={period}
            onChange={(e) => setPeriod(Number(e.target.value))}
          >
            {[7, 14, 30].map((n) => (
              <option value={n} key={n}>
                {n} days
              </option>
            ))}
          </select>
        </label>
        {character === undefined ? (
          <>
            <label>
              Roster group{" "}
              <select value={activeGroup} onChange={(e) => setGroup(e.target.value)}>
                <option value="">All included characters</option>
                {org.data?.groups.map((g) => (
                  <option value={g.id} key={g.id}>{g.name}</option>
                ))}
              </select>
            </label>
            <Link to="/preferences" search={{ section: "features" }}>Gold preferences</Link>
          </>
        ) : (
          <Link to="/history" search={{ view: "gold" }}>Show roster gold history</Link>
        )}
        <form
          className="actions"
          onSubmit={(e) => {
            e.preventDefault();
            setStart(draftStart);
          }}
        >
          <label>
            A day starts at{" "}
            <input
              type="text"
              required
              pattern="([01][0-9]|2[0-3]):[0-5][0-9]"
              maxLength={5}
              placeholder="HH:MM"
              title="24-hour time, HH:MM"
              value={draftStart}
              onChange={(e) => setDraftStart(e.target.value)}
            />
          </label>
          <Button
            type="submit"
            variant="outline"
            disabled={start === draftStart}
          >
            Apply day start
          </Button>
        </form>
        <small>
          {start} · {timezone}
        </small>
      </div>
      {org.error && <p role="alert">{org.error.message}</p>}
      {result.error ? (
        <p role="alert">{result.error.message}</p>
      ) : !data ? (
        <p role="status">Loading gold history…</p>
      ) : (
        <>
          <section className="panel">
            <h2>
              {character !== undefined && data.characters[0] && `${data.characters[0].name} · `}
              {measures[basis].title}
            </h2>
            <dl className="gold-summary">
              {fields.map(([key, label]) => (
                <div key={key}>
                  <dt>{label}</dt>
                  <dd>{amount(data.summary[key])}</dd>
                </div>
              ))}
            </dl>
            <p>
              {measures[basis].description}{" "}
              A dash means there were too few observations to measure a change.
            </p>
            {basis === "selected" && today && (
              <dl className="gold-summary" aria-label="Today’s observed components">
                {goldComponents.map(([key, label]) => (
                  <div key={key}>
                    <dt>{label}</dt>
                    <dd>{amount(today[key])}</dd>
                  </div>
                ))}
              </dl>
            )}
          </section>
          <GoldByDay days={data.days} />
          <section className="panel">
            <h2>By character</h2>
            {data.characters.length ? (
              <div className="table-scroll">
                <table>
                  <thead>
                    <tr>
                      <th>Character</th>
                      {fields.map(([key, label]) => (
                        <th key={key}>{label}</th>
                      ))}
                    </tr>
                  </thead>
                  <tbody>
                    {data.characters.map((c) => (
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
                          <td key={key}>{amount(c.summary[key])}</td>
                        ))}
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            ) : (
              <p>No characters counted in this selection.</p>
            )}
          </section>
        </>
      )}
    </>
  );
}
