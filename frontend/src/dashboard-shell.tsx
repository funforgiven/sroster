import { Dialog } from "@base-ui/react/dialog";
import { Menu } from "@base-ui/react/menu";
import { Link, useRouterState } from "@tanstack/react-router";
import {
  ArrowLeft, Bell, CalendarDays, Ellipsis, History, LayoutTemplate, Map,
  NotebookPen, Package, PanelLeftClose, PanelLeftOpen, Plug, Settings, Share2,
  ShieldAlert, Store, Tv, UserRound, Users, X, type LucideIcon,
} from "lucide-react";
import { useEffect, useLayoutEffect, useRef, useState, useSyncExternalStore, type MouseEvent, type ReactNode } from "react";
import { AlertBell } from "./alerts";
import { InstallApp } from "./app-install";
import { Button } from "./components/ui/button";
import { NavigationIcon, type NavigationTone } from "./components/navigation-icon";
import { DashboardLock } from "./dashboard-lock";
import { useNotifications } from "./reminders";
import { readableQueryData, type Session } from "./lib/api";
import { characterPresence } from "./lib/character-presence";
import type { NavigationIconStyle } from "./lib/appearance";
import {
  currentDashboardPage, dashboardCharacterId, desktopGroups, isPrimaryPage, otherDashboardPages, primaryPages,
  type DashboardPage, type NavigationRoster,
} from "./lib/dashboard-navigation";
import { useCopy, useLocale } from "./lib/locale";
import { useNavigationRoster } from "./lib/party";
import { useCharacterSections } from "./lib/roster-organization";
import type { DashboardConnection } from "./lib/roster-connection";
import { rosterTableCopy } from "./lib/roster-table-copy";
import { shellCopy } from "./lib/shell-copy";
import "./dashboard-shell.css";

type ActivePage = ReturnType<typeof currentDashboardPage>;
const entries = {
  "/": ["roster", Users, "mint"],
  "/map": ["map", Map, "sky"],
  "/items": ["items", Package, "gold"],
  "/market": ["market", Store, "gold"],
  "/layouts": ["layouts", LayoutTemplate, "lilac"],
  "/history": ["history", History, "sky"],
  "/schedules": ["schedules", CalendarDays, "sky"],
  "/notes": ["notes", NotebookPen, "lilac"],
  "/alerts": ["alerts", ShieldAlert, "gold"],
  "/notifications": ["reminders", Bell, "gold"],
  "/installations": ["installations", Plug, "sky"],
  "/sharing": ["sharing", Share2, "lilac"],
  "/overlay": ["overlay", Tv, "lilac"],
  "/preferences": ["preferences", Settings, "sky"],
} satisfies Record<DashboardPage, readonly [keyof typeof shellCopy, LucideIcon, NavigationTone]>;

const desktopQuery = "(min-width: 1024px)";
const railPreference = "sroster.navigation.collapsed";
const contentId = "dashboard-content";

function watchDesktop(update: () => void) {
  const media = window.matchMedia(desktopQuery);
  media.addEventListener("change", update);
  return () => media.removeEventListener("change", update);
}

function collapsedByDefault() {
  try {
    return localStorage.getItem(railPreference) === "true";
  } catch {
    return false;
  }
}

export function Brand() {
  return <Link to="/" className="brand" aria-label="Sroster">
    <span className="mark" aria-hidden="true">S</span>
    <span className="dashboard-brand-word">Sroster</span>
  </Link>;
}

function DashboardLink({ page, current, collapsed, mobile, party, unreadReminders, onClick }: {
  page: DashboardPage;
  current: ActivePage;
  collapsed?: boolean;
  mobile?: boolean;
  party?: NavigationRoster;
  unreadReminders?: number;
  onClick?: (event: MouseEvent<HTMLAnchorElement>) => void;
}) {
  const t = useCopy(shellCopy);
  const locale = useLocale();
  const [label, Icon, tone] = entries[page];
  const name = t(mobile && page === "/" ? "home" : mobile && page === "/map" ? "shortMap" : label);
  const active = page === current || (page === "/" && current === "character");
  let count: string | undefined;
  let accessibleName = name;
  if (page === "/" && party) {
    const online = party.online.toLocaleString(locale);
    const total = party.members.length.toLocaleString(locale);
    count = `${online}/${total}`;
    accessibleName = t("rosterOnline", { online, total });
  } else if (page === "/notifications" && unreadReminders) {
    count = unreadReminders.toLocaleString(locale);
    accessibleName = t("remindersUnread", { count });
  }
  return <Link to={page} activeOptions={{ exact: true, includeSearch: false }}
    inactiveProps={active ? { "aria-current": "location" } : undefined}
    className="dashboard-nav-link" data-current={active || undefined}
    title={collapsed ? accessibleName : undefined} aria-label={accessibleName} onClick={onClick}>
    <NavigationIcon icon={Icon} tone={tone} />
    <span className="dashboard-nav-label">{name}</span>
    {count && !collapsed && <span className="badge dashboard-nav-count" data-tone={page === "/" ? "ok" : undefined}
      aria-hidden="true">{count}</span>}
  </Link>;
}

function CharacterShortcuts({ members, characterId, open: initiallyOpen, expanded, onClick }: {
  members: NavigationRoster["members"];
  characterId?: string;
  open?: boolean;
  expanded?: boolean;
  onClick?: (event: MouseEvent<HTMLAnchorElement>) => void;
}) {
  const t = useCopy(shellCopy);
  const rosterText = useCopy(rosterTableCopy);
  const sections = useCharacterSections(members);
  if (!members.length) return null;
  const lists = sections.map(({ group, members }) => {
      const label = group?.name ?? (sections.length > 1 ? rosterText("ungrouped") : undefined);
      const links = <ul aria-label={label}>
        {members.map((member) => {
          const id = String(member.id);
          const presence = characterPresence(member);
          const status = t(presence === "stale" ? "offline" : presence);
          return <li key={id}>
            <Link to="/characters/$id" params={{ id }} activeOptions={{ includeSearch: false }}
              className="dashboard-character-link" data-current={characterId === id || undefined}
              onClick={onClick} aria-label={`${member.name}, ${member.server}, ${status}`}>
              <span className="dashboard-status-dot" data-online={member.online || undefined} aria-hidden="true" />
              <span className="dashboard-character-name">{member.name}</span>
              <small>{member.server}</small>
            </Link>
          </li>;
        })}
      </ul>;
      return label ? <details className="dashboard-character-group" key={group?.id ?? "ungrouped"} open>
        <summary className="character-group-label">{label}</summary>
        {links}
      </details> : <div key="ungrouped">{links}</div>;
  });
  return expanded ? <div className="dashboard-characters">{lists}</div>
    : <details className="dashboard-characters" open={initiallyOpen}>
      <summary>{t("characterShortcuts")}</summary>{lists}
    </details>;
}

function DesktopRail({ collapsed, toggle, current, party, characterId, iconStyle, unreadReminders }: {
  collapsed: boolean;
  toggle: () => void;
  current: ActivePage;
  party?: NavigationRoster;
  characterId?: string;
  iconStyle: NavigationIconStyle;
  unreadReminders?: number;
}) {
  const t = useCopy(shellCopy);
  const ToggleIcon = collapsed ? PanelLeftOpen : PanelLeftClose;
  const toggleLabel = t(collapsed ? "expandNavigation" : "collapseNavigation");
  return <aside className="dashboard-rail">
    <div className="dashboard-rail-header">
      <Brand />
      <Button className="dashboard-tool" variant="ghost" onClick={toggle}
        aria-label={toggleLabel} title={toggleLabel} aria-expanded={!collapsed} aria-controls="dashboard-navigation">
        <ToggleIcon aria-hidden="true" />
      </Button>
    </div>
    <nav id="dashboard-navigation" className="dashboard-rail-navigation" aria-label={t("navigation")}
      data-icon-style={iconStyle}>
      {desktopGroups.map((group) => <ul className="dashboard-nav-group" key={group[0]}>
        {group.map((page) => <li key={page}>
          <DashboardLink page={page} current={current} collapsed={collapsed} party={party} unreadReminders={unreadReminders} />
          {page === "/" && <CharacterShortcuts members={party?.members ?? []} characterId={characterId} open />}
        </li>)}
      </ul>)}
    </nav>
  </aside>;
}

function MobileNavigation({ current, pathname, members, characterId, iconStyle, unreadReminders }: {
  current: ActivePage;
  pathname: string;
  members: NavigationRoster["members"];
  characterId?: string;
  iconStyle: NavigationIconStyle;
  unreadReminders?: number;
}) {
  const t = useCopy(shellCopy);
  const [open, setOpen] = useState(false);
  const [pickerOpen, setPickerOpen] = useState(false);
  const navigated = useRef(false);
  const trigger = useRef<HTMLButtonElement>(null);
  const pickerTrigger = useRef<HTMLButtonElement>(null);
  useEffect(() => { setOpen(false); setPickerOpen(false); }, [pathname]);

  function follow(event: MouseEvent<HTMLAnchorElement>) {
    if (event.button !== 0 || event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
    navigated.current = true;
    setOpen(false);
    setPickerOpen(false);
  }

  return <nav className="dashboard-bottom" aria-label={t("navigation")} data-icon-style={iconStyle}>
    {primaryPages.map((page) => <DashboardLink key={page} page={page} current={current} mobile />)}
    <Dialog.Root open={pickerOpen} onOpenChange={(next) => {
      if (next) navigated.current = false;
      setPickerOpen(next);
    }}>
      <Dialog.Trigger render={<Button ref={pickerTrigger} variant="ghost" className="dashboard-nav-link" />}
        aria-label={t("switchCharacter")} data-current={current === "character" || undefined}>
        <NavigationIcon icon={Users} />
        <span className="dashboard-nav-label">{t("characters")}</span>
      </Dialog.Trigger>
      <Dialog.Portal>
        <Dialog.Backdrop className="pin-backdrop dashboard-more-backdrop" />
        <Dialog.Popup className="dashboard-more dashboard-character-picker" data-icon-style={iconStyle}
          finalFocus={() => navigated.current ? document.getElementById(contentId) : pickerTrigger.current}>
          <div className="dashboard-more-header">
            <Dialog.Title>{t("switchCharacter")}</Dialog.Title>
            <Dialog.Close render={<Button variant="ghost" className="dashboard-tool" aria-label={t("closeNavigation")} />}>
              <X aria-hidden="true" />
            </Dialog.Close>
          </div>
          {members.length ? <CharacterShortcuts members={members} characterId={characterId} expanded onClick={follow} />
            : <p>{t("noCharacters")}</p>}
        </Dialog.Popup>
      </Dialog.Portal>
    </Dialog.Root>
    <Dialog.Root open={open} onOpenChange={(next) => {
      if (next) navigated.current = false;
      setOpen(next);
    }}>
      <Dialog.Trigger render={<Button ref={trigger} variant="ghost" className="dashboard-nav-link" />}
        data-current={(!!current && !isPrimaryPage(current)) || undefined}>
        <NavigationIcon icon={Ellipsis} />
        <span className="dashboard-nav-label">{t("more")}</span>
      </Dialog.Trigger>
      <Dialog.Portal>
        <Dialog.Backdrop className="pin-backdrop dashboard-more-backdrop" />
        <Dialog.Popup className="dashboard-more" data-icon-style={iconStyle}
          finalFocus={() => navigated.current ? document.getElementById(contentId) : trigger.current}>
          <div className="dashboard-more-header">
            <Dialog.Title>{t("morePages")}</Dialog.Title>
            <Dialog.Close render={<Button variant="ghost" className="dashboard-tool" aria-label={t("closeNavigation")} />}>
              <X aria-hidden="true" />
            </Dialog.Close>
          </div>
          <nav aria-label={t("morePages")} className="dashboard-more-links">
            {otherDashboardPages.map((page) => <DashboardLink key={page} page={page} current={current}
              unreadReminders={unreadReminders} onClick={follow} />)}
            <Link to="/account" className="dashboard-nav-link" data-current={current === "/account" || undefined} onClick={follow}>
              <NavigationIcon icon={UserRound} tone="lilac" />
              <span className="dashboard-nav-label">{t("account")}</span>
            </Link>
          </nav>
        </Dialog.Popup>
      </Dialog.Portal>
    </Dialog.Root>
  </nav>;
}

function AccountMenu({ user, desktop, signOut }: {
  user: NonNullable<Session["user"]>;
  desktop: boolean;
  signOut: () => Promise<void>;
}) {
  const t = useCopy(shellCopy);
  const displaySelected = useRef(false);
  return <Menu.Root onOpenChange={(open) => { if (open) displaySelected.current = false; }}>
    <Menu.Trigger render={<Button variant="outline"
      className={desktop ? "dashboard-account" : "dashboard-tool"}
      aria-label={t("account")} title={t("account")} />}>
      <UserRound aria-hidden="true" />
      {desktop && <span>{user.name}</span>}
    </Menu.Trigger>
    <Menu.Portal>
      <Menu.Positioner className="theme-positioner" align="end" sideOffset={8}>
        <Menu.Popup className="theme-menu dashboard-account-menu" aria-label={t("account")}
          finalFocus={() => displaySelected.current ? document.getElementById("dashboard-display") : true}>
          <Menu.LinkItem render={<Link to="/account" />} closeOnClick className="theme-menu-item">{t("account")}</Menu.LinkItem>
          <Menu.LinkItem href="#dashboard-display" closeOnClick className="theme-menu-item"
            onClick={() => { displaySelected.current = true; }}>{t("displaySettings")}</Menu.LinkItem>
          <Menu.Separator className="dashboard-menu-separator" />
          <Menu.LinkItem href="/auth/login?select_account=true" className="theme-menu-item">{t("switchAccount")}</Menu.LinkItem>
          <Menu.Item className="theme-menu-item" onClick={() => void signOut()}>{t("signOut")}</Menu.Item>
        </Menu.Popup>
      </Menu.Positioner>
    </Menu.Portal>
  </Menu.Root>;
}

const connectionDetails = {
  connecting: "connectingDetail", live: "liveDetail", refreshing: "refreshingDetail",
} as const satisfies Record<DashboardConnection, keyof typeof shellCopy>;

export function DashboardShell({ children, footer, user, csrf, connection, iconStyle, signOut }: {
  children: ReactNode;
  footer: ReactNode;
  user: NonNullable<Session["user"]>;
  csrf: string;
  connection: DashboardConnection;
  iconStyle: NavigationIconStyle;
  signOut: () => Promise<void>;
}) {
  const t = useCopy(shellCopy);
  const pathname = useRouterState({ select: (state) => state.location.pathname });
  const current = currentDashboardPage(pathname);
  const characterId = dashboardCharacterId(pathname);
  const desktop = useSyncExternalStore(watchDesktop, () => window.matchMedia(desktopQuery).matches, () => false);
  const previousDesktop = useRef(desktop);
  const main = useRef<HTMLElement>(null);
  const [collapsed, setCollapsed] = useState(collapsedByDefault);
  const roster = readableQueryData(useNavigationRoster());
  const reminders = useNotifications();
  const member = roster?.members.find(({ id }) => String(id) === characterId);
  const title = current === "character" ? member?.name ?? t("character")
    : current === "/account" ? t("account")
    : current === "feedback" ? t("feedbackInbox")
    : current ? t(entries[current][0]) : "Sroster";
  const connectionDetail = t(connectionDetails[connection]);

  useLayoutEffect(() => {
    if (previousDesktop.current !== desktop && document.activeElement === document.body) {
      main.current?.focus({ preventScroll: true });
    }
    previousDesktop.current = desktop;
  }, [desktop]);

  function toggleRail() {
    const next = !collapsed;
    setCollapsed(next);
    try {
      localStorage.setItem(railPreference, String(next));
    } catch {
      // Preserve the current view when browser storage is disabled.
    }
  }

  return <div className="dashboard-shell" data-view={desktop ? "desktop" : "mobile"} data-collapsed={collapsed || undefined}>
    <a className="dashboard-skip" href={`#${contentId}`}>{t("skipContent")}</a>
    {desktop && <DesktopRail collapsed={collapsed} toggle={toggleRail} current={current} party={roster}
      characterId={characterId} iconStyle={iconStyle} unreadReminders={reminders.data?.unread} />}
    <div className="dashboard-workspace">
      <header className="dashboard-topbar">
        <div className="dashboard-topbar-inner">
          {(!desktop && current === "character") && <Link to="/" className="dashboard-back"
            aria-label={t("backToRoster")} title={t("backToRoster")}><ArrowLeft size={19} aria-hidden="true" /></Link>}
          <span className="dashboard-location">{title}</span>
          <div className="dashboard-utilities">
            <span className="dashboard-connection-slot" role="status" title={connectionDetail}>
              <span className="badge dashboard-connection" data-dot
                data-tone={connection === "live" ? "ok" : connection === "refreshing" ? "warn" : undefined}>
                <span aria-hidden="true">{t(connection)}</span>
                <span className="sr-only">{connectionDetail}</span>
              </span>
              {(["connecting", "refreshing"] as const).map((state) => (
                <span key={state} className="badge dashboard-connection dashboard-connection-size" data-dot aria-hidden="true">
                  <span>{t(state)}</span>
                </span>
              ))}
            </span>
            <InstallApp pathname={pathname} />
            <AlertBell csrf={csrf} locked={user.locked} />
            <DashboardLock user={user} csrf={csrf} compact />
            <AccountMenu user={user} desktop={desktop} signOut={signOut} />
          </div>
        </div>
      </header>
      <main id={contentId} ref={main} tabIndex={-1}>{children}</main>
      {footer}
    </div>
    {!desktop && <MobileNavigation current={current} pathname={pathname} members={roster?.members ?? []}
      characterId={characterId} iconStyle={iconStyle} unreadReminders={reminders.data?.unread} />}
  </div>;
}
