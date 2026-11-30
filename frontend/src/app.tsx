import { AlertBell, Alerts } from "./alerts";
import { DashboardLock } from "./dashboard-lock";
import { Notifications, NotificationLink } from "./reminders";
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
import { Suspense, useState } from "react";
import {
  CalendarDays, History, LayoutTemplate, ListChecks, Map, Newspaper, NotebookPen,
  Package, Plug, Settings, Share2, ShieldAlert, Store, Tv, Users,
} from "lucide-react";
import { NavigationIcon } from "./components/navigation-icon";
import { Button, buttonVariants } from "./components/ui/button";
import { post } from "./lib/api";
import { useAppearance } from "./lib/appearance";
import { useSession } from "./lib/session";
import { useLiveRoster } from "./lib/live";
import { PartyView } from "./roster";
import { parseCharacterPanel, type CharacterPanel } from "./lib/character-panels";
import { gallerySearch } from "./lib/layout-gallery";
import { copyFor, localeSearch, LocaleContext } from "./lib/locale";
import { shellCopy } from "./lib/shell-copy";
import { type ChangelogSearch } from "./changelog";
import { ThemeMenu, ThemeToggle, useDashboardTheme } from "./theme";
import { LanguageMenu, useDashboardLanguage } from "./language";
import { FeedbackControls } from "./feedback";
import "./app.css";

const queries = new QueryClient({
  defaultOptions: { queries: { retry: false, staleTime: 3000 } },
});
const RecentNews = lazyRouteComponent(() => import("./news"), "RecentNews");
function Layout() {
  const stream = useRouterState({
    select: (s) => s.location.pathname.replace(/\/$/, "") === "/stream",
  });
  return stream ? <Outlet /> : <DashboardLayout />;
}
function DashboardLayout() {
  const session = useSession();
  const user = session.data?.user;
  const pathname = useRouterState({ select: (s) => s.location.pathname });
  const marketPage = pathname.replace(/\/$/, "") === "/market";
  const galleryPage = pathname === "/layouts" || pathname.startsWith("/layouts/");
  const newsPage = pathname === "/news" || pathname.startsWith("/news/");
  const changelogPage = pathname.replace(/\/$/, "") === "/changelog";
  const feedbackReviewPage = pathname === "/feedback/review" || pathname.startsWith("/feedback/review/");
  const publicPage = pathname.replace(/\/$/, "") === "/shared";
  const localNotes = ["/notes", "/notifications"].includes(pathname.replace(/\/$/, ""));
  const englishPage = marketPage || galleryPage || feedbackReviewPage || publicPage ||
    (!!user && !localNotes && !newsPage && !changelogPage);
  const online = useLiveRoster(!!user && !publicPage);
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
  return (
    <LocaleContext.Provider value={language.locale}>
      <header>
        <div className="bar">
          <Link to="/" className="brand">
            <span className="mark" aria-hidden="true">
              S
            </span>
            Sroster
          </Link>
          {user && !publicPage && (
            <>
              <nav aria-label={copy("navigation")} className="main-navigation"
                data-icon-style={appearance.data?.icon_style ?? "standard"}>
                <Link to="/" activeOptions={{ exact: true }}><NavigationIcon icon={Users} />{copy("roster")}</Link>
                <Link to="/map"><NavigationIcon icon={Map} tone="sky" />{copy("map")}</Link>
                <Link to="/items"><NavigationIcon icon={Package} tone="gold" />{copy("items")}</Link>
                <Link to="/market"><NavigationIcon icon={Store} tone="gold" />{copy("market")}</Link>
                <Link to="/layouts"><NavigationIcon icon={LayoutTemplate} tone="lilac" />{copy("layouts")}</Link>
                <Link to="/history"><NavigationIcon icon={History} tone="sky" />{copy("history")}</Link>
                <Link to="/schedules"><NavigationIcon icon={CalendarDays} tone="sky" />{copy("schedules")}</Link>
                <Link to="/notes"><NavigationIcon icon={NotebookPen} tone="lilac" />{copy("notes")}</Link>
                <Link to="/alerts"><NavigationIcon icon={ShieldAlert} tone="gold" />{copy("alerts")}</Link>
                <AlertBell csrf={session.data?.csrf_token ?? ""} locked={user.locked} />
                <NotificationLink />
                <Link to="/installations"><NavigationIcon icon={Plug} tone="sky" />{copy("installations")}</Link>
                <Link to="/sharing"><NavigationIcon icon={Share2} tone="lilac" />{copy("sharing")}</Link>
                <Link to="/overlay"><NavigationIcon icon={Tv} tone="lilac" />{copy("overlay")}</Link>
                <Link to="/preferences"><NavigationIcon icon={Settings} tone="sky" />{copy("preferences")}</Link>
                <Link to="/changelog"><NavigationIcon icon={ListChecks} tone="sky" />{copy("changelog")}</Link>
                <Link to="/news"><NavigationIcon icon={Newspaper} tone="gold" />{copy("news")}</Link>
              </nav>
              <div className="user">
                <span className={online ? "online" : "muted"}>
                  {copy(online ? "live" : "connecting")}
                </span>
                <Link to="/account" aria-label={copy("account")}>
                  {user.name}
                </Link>
                <ThemeMenu control={theme} />
                <LanguageMenu control={language} />
                <DashboardLock user={user} csrf={session.data!.csrf_token!} />
                <a href="/auth/login?select_account=true">{copy("switchAccount")}</a>
                <Button variant="outline" onClick={signOut}>
                  {copy("signOut")}
                </Button>
              </div>
            </>
          )}
        </div>
      </header>
      <main tabIndex={-1} lang={englishPage ? "en" : undefined}>
        {failure && <p role="alert" lang="en">{failure}</p>}
        {theme.error && <p role="alert" lang="en">{theme.error.message}</p>}
        {language.error && <p role="alert" lang="en">{language.error.message}</p>}
        {!publicPage && user?.locked && (
          <p role="status" lang={language.locale}>{copy("locked")}</p>
        )}
        {publicPage || marketPage || galleryPage || newsPage || changelogPage || feedbackReviewPage ? (
          <Outlet />
        ) : session.isPending ? (
          <p role="status" lang={language.locale}>{copy("opening")}</p>
        ) : session.isError && !session.data ? (
          <p role="alert" lang="en">{session.error.message}</p>
        ) : user ? (
          <Outlet key={user.locked ? "locked" : "unlocked"} />
        ) : <>
          <section className="intro">
            <p className="eyebrow">Silkroad Online</p>
            <h1>{copy("partyRoster")}</h1>
            <div className="actions">
              <Link to="/market">{copy("browseMarket")}</Link>
              <Link to="/layouts">{copy("browseLayouts")}</Link>
              <Link to="/changelog">{copy("changelog")}</Link>
            </div>
            <p>{copy("signInHelp")}</p>
            <a className={buttonVariants()} href="/auth/login">
              {copy("signIn")}
            </a>
          </section>
          {pathname === "/" && <Suspense fallback={null}><RecentNews /></Suspense>}
        </>}
      </main>
      {user && <footer className="site-footer">
        <FeedbackControls key={session.data?.cache_scope} page={pathname} scope={session.data?.cache_scope ?? null}
          csrf={session.data?.csrf_token ?? ""} locked={user.locked} />
        <LanguageMenu control={language} />
        <ThemeToggle control={theme} />
      </footer>}
    </LocaleContext.Provider>
  );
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
  component: () => <PartyView csrf={useSession().data?.csrf_token ?? ""} />,
});
const CharacterView = lazyRouteComponent(() => import("./character"), "CharacterView");
const character = createRoute({
  getParentRoute: () => root,
  path: "/characters/$id",
  validateSearch: (search: Record<string, unknown>): { panel?: CharacterPanel } => ({
    panel: parseCharacterPanel(search.panel),
  }),
  component: () => {
    const { id } = character.useParams();
    const { panel } = character.useSearch();
    return <CharacterView key={id} id={id} panel={panel} />;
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
    return <WorldMap key={character ?? "fleet"} character={character} />;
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
    view?: "events" | "drops" | "levels" | "guild-storage" | "gold" | "summary";
    character?: number;
  } => {
    const { view, mark, character } = search;
    return {
      mark: typeof mark === "string" &&
        /^[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}$/i.test(mark)
        ? mark : undefined,
      view: view === "events" || view === "drops" || view === "levels" ||
        view === "guild-storage" || view === "gold" || view === "summary"
        ? view : undefined,
      character: view === "gold" && typeof character === "number" &&
        Number.isSafeInteger(character) && character > 0 ? character : undefined,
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
    return <Gallery search={gallery.useSearch()} select={(search) => void navigate({ search })} />;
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
const NewsArchive = lazyRouteComponent(() => import("./news"), "NewsArchive");
const NewsArticle = lazyRouteComponent(() => import("./news"), "NewsArticle");
const news = createRoute({
  getParentRoute: () => root,
  path: "/news",
  validateSearch: localeSearch,
  component: () => <NewsArchive search={news.useSearch()} />,
});
const newsArticle = createRoute({
  getParentRoute: () => root,
  path: "/news/$slug",
  validateSearch: localeSearch,
  component: () => {
    const { slug } = newsArticle.useParams();
    return <NewsArticle key={slug} slug={slug} search={newsArticle.useSearch()} />;
  },
});
const Changelog = lazyRouteComponent(() => import("./changelog"), "Changelog");
const changelog = createRoute({
  getParentRoute: () => root,
  path: "/changelog",
  validateSearch: (search: Record<string, unknown>): ChangelogSearch => {
    const kind = search.kind === "site" || search.kind === "plugin" ? search.kind : undefined;
    const page = typeof search.page === "number" && Number.isSafeInteger(search.page) && search.page > 1
      ? search.page : undefined;
    return { ...localeSearch(search), kind, page };
  },
  component: () => {
    const navigate = changelog.useNavigate();
    return <Changelog search={changelog.useSearch()} select={(search) => void navigate({ search })} />;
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
  routeTree: root.addChildren([
    party,
    character,
    mapRoute,
    schedules,
    history,
    items,
    market,
    gallery,
    publication,
    news,
    newsArticle,
    changelog,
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
