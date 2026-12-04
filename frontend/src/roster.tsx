import { lazy, Suspense, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { buttonVariants } from "./components/ui/button";
import { admissionReviewCountKey } from "./lib/admission-queries";
import { api, readableQueryData, type Party } from "./lib/api";
import { admissionCopy } from "./lib/installation-copy";
import { useLiveView } from "./lib/live-views";
import { useParty } from "./lib/party";
import { useCopy, useLocale } from "./lib/locale";
import { rosterCopy } from "./lib/roster-copy";
import { useSession } from "./lib/session";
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
  const admission = useCopy(admissionCopy);
  const shell = useCopy(shellCopy);
  const [workspace, setWorkspace] = useState<MapWorkspace>({ drafts: {} });
  const roster = useParty({ refetchInterval: 15000 });
  const scope = useSession(false).data?.cache_scope ?? null;
  const trainingKey = ["training-summary", scope];
  const liveTraining = useLiveView({ topic: "training_summary" }, trainingKey, scope !== null);
  const trainingSummary = useQuery({
    queryKey: trainingKey,
    meta: { characterAccess: true },
    queryFn: ({ signal }) => api<NonNullable<Party["training"]>>("/api/party/training", { signal }),
    enabled: scope !== null,
    refetchInterval: liveTraining ? false : 5000,
    refetchOnWindowFocus: !liveTraining,
    retry: false,
  });
  const reviewKey = admissionReviewCountKey(scope);
  const liveReview = useLiveView({ topic: "admission_review_count" }, reviewKey, scope !== null);
  const review = useQuery({
    queryKey: reviewKey,
    queryFn: ({ signal }) => api<{ pending: number }>("/api/admissions/review-count", { signal }),
    enabled: (query) => scope !== null && (!liveReview || query.state.data === undefined),
    refetchInterval: scope !== null && !liveReview ? 5000 : false,
    refetchOnWindowFocus: !liveReview,
  });
  const party = readableQueryData(roster);
  if (!party) return roster.error ? <p role="alert"><RequestErrorText error={roster.error} /></p>
    : <p role="status">{t("loadingReports")}</p>;
  const { online, members, mean_rate, now } = party;
  const training = readableQueryData(trainingSummary) ?? party.training;
  const formatList = new Intl.ListFormat(locale, { type: "unit" });
  const areas = training?.areas.length ? t(training.areas.length === 1 ? "trainingArea" : "trainingAreas", {
    areas: formatList.format(training.areas),
  }) : null;
  const monsters = training?.nearby_monsters.length ? t("nearbyMonsters", {
    names: formatList.format(training.nearby_monsters),
  }) : null;
  const activity = [areas, monsters].filter(Boolean).join(" · ");
  const pending = readableQueryData(review)?.pending ?? 0;
  const reviewAction = pending > 0 && (
    <Link to="/installations" hash="new-characters" className={buttonVariants({ variant: "outline" })}>
      {admission("reviewCount", { count: pending.toLocaleString(locale) })}
    </Link>
  );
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
          {members.length > 0 && <p className="summary muted roster-training-summary">{activity}</p>}
        </div>
        {members.length > 0 && reviewAction}
      </div>
      {!members.length && (
        <section className="panel empty">
          {reviewAction ? (
            <>
              <h2>{admission("pending")}</h2>
              {reviewAction}
            </>
          ) : (
            <>
              <h2>{t("waiting")}</h2>
              <p>{t("welcome")}</p>
              <Link to="/installations">{t("installations")}</Link>
            </>
          )}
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
              <OrganizedRoster members={members} now={now} csrf={csrf} label={t("characters")} />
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
