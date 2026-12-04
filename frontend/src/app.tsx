import { Alerts } from "./alerts";
import { Notifications } from "./reminders";
import { Overlay, StreamSource } from "./overlay";
import { Schedules } from "./schedules";
import { Notes } from "./notes";
import { Friends, Installations, SharedCharacter } from "./management";
import {
  createRootRoute,
  createRoute,
  createRouter,
  lazyRouteComponent,
  Link,
  Outlet,
  RouterProvider,
  useRouterState,
} from "@tanstack/react-router";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { useState, type ReactNode } from "react";
import { InstallApp } from "./app-install";
import { Button, buttonVariants } from "./components/ui/button";
import { Brand, DashboardShell } from "./dashboard-shell";
import { ApiError, post } from "./lib/api";
import { dashboardQueryCache } from "./lib/query-cache";
import { useAppearance } from "./lib/appearance";
import { useSession } from "./lib/session";
import { useLiveRoster } from "./lib/live";
import type { DashboardConnection } from "./lib/roster-connection";
import { LiveViewsContext } from "./lib/live-views";
import { LiveMeasurementsContext, useLiveMeasurements } from "./lib/live-measurements";
import { LiveRosterContext } from "./lib/party";
import { PartyView } from "./roster";
import { characterSearch } from "./lib/character-tabs";
import { gallerySearch } from "./lib/layout-gallery";
import { historyDayParam } from "./lib/history-day";
import { notificationSignInHref } from "./lib/notification-target";
import { copyFor, LocaleContext, useBrowserLocale } from "./lib/locale";
import { shellCopy } from "./lib/shell-copy";
import { ThemeMenu, ThemeToggle, useDashboardTheme } from "./theme";
import { LanguageMenu, useDashboardLanguage } from "./language";
import { FeedbackControls } from "./feedback";
import "./app.css";
import { RequestErrorText } from "./request-error-text";

const queries = new QueryClient({
  queryCache: dashboardQueryCache(),
  defaultOptions: { queries: { retry: false, staleTime: 3000 } },
});
function Layout() {
  const standalone = useRouterState({
    select: (s) => {
      const path = s.location.pathname.replace(/\/$/, "");
      return path === "/stream" || /^\/characters\/[^/]+\/3d$/.test(path);
    },
  });
  return standalone ? <Outlet /> : <DashboardLayout />;
}
function DashboardLayout() {
  const session = useSession();
  const user = session.data?.user;
  const pathname = useRouterState({ select: (s) => s.location.pathname });
  const publicPage = pathname.replace(/\/$/, "") === "/shared";
  const scope = user && !publicPage ? session.data?.cache_scope ?? null : null;
  const { online, connection, views } = useLiveRoster(scope);
  return (
    <LiveRosterContext.Provider value={online}>
      <LiveViewsContext.Provider value={views}>
        <DashboardContent session={session} pathname={pathname} publicPage={publicPage} connection={connection} />
      </LiveViewsContext.Provider>
    </LiveRosterContext.Provider>
  );
}

function PageMeasurements({ children, focus }: { children: ReactNode; focus?: number }) {
  const scope = useSession(false).data?.cache_scope ?? null;
  const frames = useLiveMeasurements(scope, focus, focus === undefined);
  return <LiveMeasurementsContext.Provider value={frames}>{children}</LiveMeasurementsContext.Provider>;
}

function DashboardContent({ session, pathname, publicPage, connection }: {
  session: ReturnType<typeof useSession>;
  pathname: string;
  publicPage: boolean;
  connection: DashboardConnection;
}) {
  const user = session.data?.user;
  useSession(true, connection === "live" ? 60_000 : 5000);
  const marketPage = pathname.replace(/\/$/, "") === "/market";
  const galleryPage = pathname === "/layouts" || pathname.startsWith("/layouts/");
  const feedbackReviewPage = pathname === "/feedback/review" || pathname.startsWith("/feedback/review/");
  const standalonePage = marketPage || galleryPage || feedbackReviewPage || publicPage;
  const appearance = useAppearance(!!user);
  const theme = useDashboardTheme(session.data, appearance.data);
  const language = useDashboardLanguage(session.data, appearance.data);
  const copy = copyFor(shellCopy, language.locale);
  const [failure, setFailure] = useState("");
  async function signOut() {
    try {
      await post("/auth/logout", session.data!.csrf_token!);
      queries.clear();
      location.assign("/");
    } catch (e) {
      setFailure((e as Error).message);
    }
  }
  const content = <>
    {failure && <p role="alert"><RequestErrorText error={failure} /></p>}
    {theme.error && <p role="alert"><RequestErrorText error={theme.error} /></p>}
    {language.error && <p role="alert"><RequestErrorText error={language.error} /></p>}
    {!publicPage && user?.locked && (
      <p role="status" lang={language.locale}>{copy("locked")}</p>
    )}
    {standalonePage ? (
      <Outlet />
    ) : session.isPending ? (
      <p role="status" lang={language.locale}>{copy("opening")}</p>
    ) : session.isError && !session.data ? (
      <p role="alert"><RequestErrorText error={session.error} /></p>
    ) : user ? (
      <Outlet key={user.locked ? "locked" : "unlocked"} />
    ) : (
      <section className="intro">
        <p className="eyebrow">Silkroad Online</p>
        <h1>{copy("partyRoster")}</h1>
        <div className="actions">
          <Link to="/market">{copy("browseMarket")}</Link>
          <Link to="/layouts">{copy("browseLayouts")}</Link>
        </div>
        <p>{copy("signInHelp")}</p>
        <a className={buttonVariants()} href={notificationSignInHref(pathname)}>{copy("signIn")}</a>
      </section>
    )}
  </>;
  const footer = user && <footer className="site-footer" id="dashboard-display" tabIndex={-1}>
    <FeedbackControls key={session.data?.cache_scope} page={pathname} scope={session.data?.cache_scope ?? null}
      csrf={session.data?.csrf_token ?? ""} locked={user.locked} />
    <div className="dashboard-display-controls" role="group" aria-label={copy("displaySettings")}>
      <LanguageMenu control={language} />
      <ThemeMenu control={theme} />
      <ThemeToggle control={theme} />
    </div>
  </footer>;
  return (
    <LocaleContext.Provider value={language.locale}>
      {user && !publicPage ? (
        <DashboardShell key={session.data?.cache_scope} user={user} csrf={session.data?.csrf_token ?? ""} connection={connection}
          iconStyle={appearance.data?.icon_style ?? "standard"}
          signOut={signOut} footer={footer}>
          {content}
        </DashboardShell>
      ) : <>
        <header className="public-header"><div className="bar"><Brand /><InstallApp pathname={pathname} /></div></header>
        <main tabIndex={-1}>{content}</main>
        {footer}
      </>}
    </LocaleContext.Provider>
  );
}
function PageProblem({ error, reset }: { error?: unknown; reset?: () => void }) {
  const session = useSession();
  const appearance = useAppearance(!!session.data?.user);
  const browser = useBrowserLocale();
  const locale = session.data?.user ? appearance.data?.locale ?? "en" : browser;
  const t = copyFor(shellCopy, locale);
  return <section className="panel stack" lang={locale}>
    <h1>{t(reset ? "pageFailed" : "pageMissing")}</h1>
    {error instanceof ApiError && <p role="alert"><LocaleContext.Provider value={locale}>
      <RequestErrorText error={error} />
    </LocaleContext.Provider></p>}
    <div className="actions">
      {reset && <Button variant="outline" onClick={reset}>{t("retryPage")}</Button>}
      <Link to="/">{t("backToRoster")}</Link>
    </div>
  </section>;
}

const root = createRootRoute({ component: Layout });
const account = createRoute({
  getParentRoute: () => root,
  path: "/account",
  component: lazyRouteComponent(() => import("./account"), "Account"),
});
const preferences = createRoute({
  getParentRoute: () => root,
  path: "/preferences",
  validateSearch: (search: Record<string, unknown>): { section?: "appearance" | "features" } =>
    search.section === "appearance" || search.section === "features" ? { section: search.section } : {},
  component: lazyRouteComponent(() => import("./preferences"), "Preferences"),
});
const party = createRoute({
  getParentRoute: () => root,
  path: "/",
  component: () => <PageMeasurements><PartyView csrf={useSession().data?.csrf_token ?? ""} /></PageMeasurements>,
});
const CharacterView = lazyRouteComponent(() => import("./character"), "CharacterView");
const DetachedWorld3d = lazyRouteComponent(() => import("./world3d/viewer"), "DetachedWorld3d");
const character = createRoute({
  getParentRoute: () => root,
  path: "/characters/$id",
  validateSearch: characterSearch,
  component: () => {
    const { id } = character.useParams();
    const panel = character.useSearch({ select: (search) => search.panel });
    const showFleet = !panel || panel === "overview" || panel === "map";
    return <PageMeasurements focus={showFleet ? undefined : Number(id)}>
      <CharacterView key={id} id={id} panel={panel} />
    </PageMeasurements>;
  },
});
const character3d = createRoute({
  getParentRoute: () => root,
  path: "/characters/$id/3d",
  component: () => {
    const { id } = character3d.useParams();
    return <DetachedWorld3d key={id} id={id} />;
  },
});
const installs = createRoute({
  getParentRoute: () => root,
  path: "/installations",
  component: () => <Installations csrf={useSession().data?.csrf_token ?? ""} />,
});
const friends = createRoute({
  getParentRoute: () => root,
  path: "/sharing",
  component: () => {
    const s = useSession().data;
    return (
      <Friends
        csrf={s?.csrf_token ?? ""}
        friendCode={s?.user?.friend_code ?? ""}
      />
    );
  },
});
const alerts = createRoute({
  getParentRoute: () => root,
  path: "/alerts",
  component: () => <Alerts csrf={useSession().data?.csrf_token ?? ""} />,
});
const notifications = createRoute({
  getParentRoute: () => root,
  path: "/notifications",
  component: () => <Notifications csrf={useSession().data?.csrf_token ?? ""} />,
});
const notes = createRoute({
  getParentRoute: () => root,
  path: "/notes",
  component: () => <Notes csrf={useSession().data?.csrf_token ?? ""} />,
});
const WorldMap = lazyRouteComponent(() => import("./map"), "WorldMap");
const mapRoute = createRoute({
  getParentRoute: () => root,
  path: "/map",
  validateSearch: (search: Record<string, unknown>): { character?: number } => {
    const id = Number(search.character);
    return Number.isSafeInteger(id) && id > 0 ? { character: id } : {};
  },
  component: () => {
    const { character } = mapRoute.useSearch();
    return <PageMeasurements><WorldMap key={character ?? "fleet"} character={character} /></PageMeasurements>;
  },
});
const schedules = createRoute({
  getParentRoute: () => root,
  path: "/schedules",
  component: () => <Schedules csrf={useSession().data?.csrf_token ?? ""} />,
});
const history = createRoute({
  getParentRoute: () => root,
  path: "/history",
  validateSearch: (search: Record<string, unknown>): {
    mark?: string;
    view?: "events" | "drops" | "levels" | "deaths" | "guild-storage" | "gold" | "summary";
    character?: number;
    date?: string;
  } => {
    const { view, mark, character, date } = search;
    return {
      mark: typeof mark === "string" &&
        /^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$/i.test(mark)
        ? mark : undefined,
      view: view === "events" || view === "drops" || view === "levels" || view === "deaths" ||
        view === "guild-storage" || view === "gold" || view === "summary"
        ? view : undefined,
      character: view === "gold" && typeof character === "number" &&
        Number.isSafeInteger(character) && character > 0 ? character : undefined,
      date: view === "summary" ? historyDayParam(date) : undefined,
    };
  },
  component: lazyRouteComponent(() => import("./history"), "History"),
});
const market = createRoute({
  getParentRoute: () => root,
  path: "/market",
  component: lazyRouteComponent(() => import("./market")),
});
const Gallery = lazyRouteComponent(() => import("./layout-gallery"), "LayoutGallery");
const PublishedLayout = lazyRouteComponent(() => import("./layout-gallery"), "PublishedLayout");
const gallery = createRoute({
  getParentRoute: () => root,
  path: "/layouts",
  validateSearch: gallerySearch,
  component: () => {
    const navigate = gallery.useNavigate();
    return <Gallery search={gallery.useSearch()} select={(search) => void navigate({ search, state: true })} />;
  },
});
const publication = createRoute({
  getParentRoute: () => root,
  path: "/layouts/$id",
  validateSearch: gallerySearch,
  component: () => {
    const { id } = publication.useParams();
    return <PublishedLayout key={id} id={id} search={publication.useSearch()} />;
  },
});
const items = createRoute({
  getParentRoute: () => root,
  path: "/items",
  component: lazyRouteComponent(() => import("./items"), "ItemSearch"),
});
const FeedbackReview = lazyRouteComponent(() => import("./feedback-review"), "FeedbackReview");
const feedbackInbox = createRoute({
  getParentRoute: () => root,
  path: "/feedback/review",
  component: () => <FeedbackReview />,
});
const feedbackEntry = createRoute({
  getParentRoute: () => root,
  path: "/feedback/review/$id",
  component: () => <FeedbackReview id={feedbackEntry.useParams().id} />,
});
const overlay = createRoute({
  getParentRoute: () => root,
  path: "/overlay",
  component: () => <Overlay csrf={useSession().data?.csrf_token ?? ""} />,
});
const stream = createRoute({
  getParentRoute: () => root,
  path: "/stream",
  component: StreamSource,
});
const shared = createRoute({
  getParentRoute: () => root,
  path: "/shared",
  component: SharedCharacter,
});
const router = createRouter({
  defaultNotFoundComponent: () => <PageProblem />,
  defaultErrorComponent: ({ error, reset }) => <PageProblem error={error} reset={reset} />,
  routeTree: root.addChildren([
    party,
    character,
    character3d,
    mapRoute,
    schedules,
    history,
    items,
    market,
    gallery,
    publication,
    feedbackInbox,
    feedbackEntry,
    notes,
    alerts,
    notifications,
    installs,
    account,
    preferences,
    friends,
    overlay,
    stream,
    shared,
  ]),
});
declare module "@tanstack/react-router" {
  interface Register {
    router: typeof router;
  }
}
export function App() {
  return (
    <QueryClientProvider client={queries}>
      <RouterProvider router={router} />
    </QueryClientProvider>
  );
}
