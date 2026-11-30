export const primaryPages = ["/", "/map", "/history", "/alerts"] as const;
export const otherDashboardPages = [
  "/schedules", "/notes", "/items", "/market", "/overlay", "/layouts",
  "/notifications", "/installations", "/sharing", "/preferences", "/changelog", "/news",
] as const;
export const desktopGroups = [
  ["/", "/map", "/history", "/schedules", "/notes", "/items", "/market"],
  ["/alerts", "/notifications", "/overlay", "/layouts"],
  ["/installations", "/sharing", "/preferences", "/changelog", "/news"],
] as const;

export type DashboardPage = typeof primaryPages[number] | typeof otherDashboardPages[number];

export function currentDashboardPage(pathname: string): DashboardPage | "/account" | "character" | "feedback" | null {
  const path = pathname.replace(/\/$/, "") || "/";
  if (path.startsWith("/characters/")) return "character";
  if (path === "/feedback/review" || path.startsWith("/feedback/review/")) return "feedback";
  if (path === "/account") return "/account";
  if (path.startsWith("/news/")) return "/news";
  if (path.startsWith("/layouts/")) return "/layouts";
  return [...primaryPages, ...otherDashboardPages].find((page) => page === path) ?? null;
}

export function dashboardCharacterId(pathname: string): string | undefined {
  return /^\/characters\/(\d+)\/?$/.exec(pathname)?.[1];
}

export function isPrimaryPage(page: DashboardPage | "character" | "feedback" | "/account" | null) {
  return page === "character" || primaryPages.some((primary) => primary === page);
}
