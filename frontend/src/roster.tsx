import { lazy, Suspense, useState } from "react";
import { Link } from "@tanstack/react-router";
import { PageTour } from "./guided-tours";
import { useParty } from "./lib/party";
import { display } from "./measurements";
import { OrganizedRoster } from "./roster-organization";
import { RosterNextSteps } from "./roster-next-steps";
import type { MapWorkspace } from "./map";

const RosterLiveMap = lazy(() =>
  import("./map").then(({ RosterLiveMap }) => ({ default: RosterLiveMap })),
);
const DashboardLayout = lazy(() => import("./dashboard-layout"));
const DashboardConsole = lazy(() => import("./dashboard-console"));
const TodayPanel = lazy(() =>
  import("./daily-summary").then((m) => ({ default: m.TodayPanel })),
);

export function PartyView({ csrf }: { csrf: string }) {
  const [workspace, setWorkspace] = useState<MapWorkspace>({ drafts: {} });
  const roster = useParty({ refetchInterval: 15000 });
  if (roster.isPending) return <p role="status">Loading character reports…</p>;
  if (roster.error) return <p role="alert">{roster.error.message}</p>;
  const { online, members, mean_rate, now } = roster.data;
  return (
    <>
      <div className="page-header">
        <div>
          <h1>Party roster</h1>
          {members.length > 0 && (
            <p className="summary">
              {online} of {members.length} online
              {mean_rate != null && (
                <> · Average {display(Math.round(mean_rate))} XP/min</>
              )}
            </p>
          )}
        </div>
      </div>
      <PageTour tour="roster" />
      {!members.length && (
        <section className="panel empty">
          <h2>Waiting for character reports</h2>
          <p>
            Create an installation credential, save it in the Sroster publisher,
            then enter the game in phBot. The roster shows reports from the last 24 hours.
          </p>
          <Link to="/installations">Open Installations</Link>
        </section>
      )}
      {members.length > 0 && <RosterNextSteps members={members} />}
      <Suspense fallback={<p role="status">Loading dashboard layout…</p>}>
        <DashboardLayout
          csrf={csrf}
          panels={{
            today: (
              <Suspense fallback={<p role="status">Loading today’s totals…</p>}>
                <TodayPanel />
              </Suspense>
            ),
            characters: (
              <section aria-label="Characters">
                <OrganizedRoster members={members} now={now} csrf={csrf} />
              </section>
            ),
            live: (
              <section id="roster-live-panel" className="roster-live-panel" aria-label="Live panel">
                <Suspense fallback={<p role="status">Loading map…</p>}>
                  <RosterLiveMap workspace={workspace} setWorkspace={setWorkspace} />
                </Suspense>
              </section>
            ),
            console: (
              <Suspense fallback={<p role="status">Loading activity…</p>}>
                <DashboardConsole members={members} />
              </Suspense>
            ),
          }}
        />
      </Suspense>
    </>
  );
}
