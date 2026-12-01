import { lazy, Suspense, useState } from "react";
import { Link } from "@tanstack/react-router";
import { useParty } from "./lib/party";
import { useCopy, useLocale } from "./lib/locale";
import { rosterCopy } from "./lib/roster-copy";
import { shellCopy } from "./lib/shell-copy";
import { OrganizedRoster } from "./roster-organization";
import type { MapWorkspace } from "./map";
import { RequestErrorText } from "./request-error-text";

const RosterLiveMap = lazy(() =>
  import("./map").then(({ RosterLiveMap }) => ({ default: RosterLiveMap })),
);
const DashboardLayout = lazy(() => import("./dashboard-layout"));
const DashboardConsole = lazy(() => import("./dashboard-console"));
const TodayPanel = lazy(() =>
  import("./daily-summary").then((m) => ({ default: m.TodayPanel })),
);

export function PartyView({ csrf }: { csrf: string }) {
  const locale = useLocale();
  const t = useCopy(rosterCopy);
  const shell = useCopy(shellCopy);
  const [workspace, setWorkspace] = useState<MapWorkspace>({ drafts: {} });
  const roster = useParty({ refetchInterval: 15000 });
  if (roster.isPending) return <p role="status">{t("loadingReports")}</p>;
  if (roster.error) return <p role="alert"><RequestErrorText error={roster.error} /></p>;
  const { online, members, mean_rate, now } = roster.data;
  return (
    <>
      <div className="page-header">
        <div>
          <h1>{shell("partyRoster")}</h1>
          {members.length > 0 && (
            <p className="summary">
              {t("onlineCount", { online: online.toLocaleString(locale), total: members.length.toLocaleString(locale) })}
              {mean_rate != null && (
                <> · {t("averageRate", { rate: Math.round(mean_rate).toLocaleString(locale) })}</>
              )}
            </p>
          )}
        </div>
      </div>
      {!members.length && (
        <section className="panel empty">
          <h2>{t("waiting")}</h2>
          <p>{t("welcome")}</p>
          <Link to="/installations">{t("installations")}</Link>
        </section>
      )}
      <Suspense fallback={<p role="status">{t("loadingLayout")}</p>}>
        <DashboardLayout
          csrf={csrf}
          panels={{
            today: (
              <Suspense fallback={<p role="status">{t("loadingToday")}</p>}>
                <TodayPanel />
              </Suspense>
            ),
            characters: (
              <section aria-label={t("characters")}>
                <OrganizedRoster members={members} now={now} csrf={csrf} />
              </section>
            ),
            live: (
              <section id="roster-live-panel" className="roster-live-panel" aria-label={t("livePanel")}>
                <Suspense fallback={<p role="status">{t("loadingMap")}</p>}>
                  <RosterLiveMap workspace={workspace} setWorkspace={setWorkspace} />
                </Suspense>
              </section>
            ),
            console: (
              <Suspense fallback={<p role="status">{t("loadingActivity")}</p>}>
                <DashboardConsole members={members} />
              </Suspense>
            ),
          }}
        />
      </Suspense>
    </>
  );
}
