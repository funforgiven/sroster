import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { Link, useLocation } from "@tanstack/react-router";
import { Button } from "./components/ui/button";
import { LayoutPreview } from "./layout-preview";
import { api, ApiError } from "./lib/api";
import { useFilteredLiveRead } from "./lib/filtered-live-read";
import {
  galleryPath, useGalleryChange,
  type GallerySearch, type Publication,
} from "./lib/layout-gallery";
import { galleryOrigin, type GalleryOrigin } from "./lib/layout-gallery-origin";
import { layoutCopy } from "./lib/layout-copy";
import { useCopy, useLocale } from "./lib/locale";
import { useSession } from "./lib/session";
import { shellCopy } from "./lib/shell-copy";
import { RequestErrorText } from "./request-error-text";

type GalleryPage = { entries: Publication[]; next_offset: number | null };
const galleryKey = "layout-gallery";
const unavailable = new ApiError(404, "Layout publication unavailable.");

function isGalleryPage(data: GalleryPage | null) {
  return Array.isArray(data?.entries);
}

function isPublication(data: Publication | null) {
  return data === null || (typeof data?.id === "string" && Array.isArray(data.board?.blocks));
}

function useGalleryOrigin(scope: string | null | undefined) {
  const state = useLocation({ select: (location) => location.state.layoutGalleryOrigin });
  return galleryOrigin(state, scope);
}

function GalleryReturnLink({ origin }: { origin: GalleryOrigin }) {
  const t = useCopy(layoutCopy);
  const shell = useCopy(shellCopy);
  switch (origin.page) {
    case "roster":
      return <Link to="/">{shell("backToRoster")}</Link>;
    case "overview":
      return <Link to="/characters/$id" params={{ id: String(origin.characterId) }} search={{ panel: "overview" }}>
        {t("backToOverview")}
      </Link>;
    case "preferences":
      return <Link to="/preferences" search={{ section: "appearance" }}
        hash={origin.surface === "roster" ? "dashboard-layouts" : "overview-layouts"}>
        {t("backToLayoutPreferences")}
      </Link>;
  }
}

function GalleryCard({ layout, detail, search, origin }: {
  layout: Publication; detail?: boolean; search: GallerySearch; origin?: GalleryOrigin;
}) {
  const t = useCopy(layoutCopy);
  const session = useSession();
  const { locked, change } = useGalleryChange();
  const locale = useLocale();
  const [clipboard, setClipboard] = useState<"copied" | "copyUnavailable">();
  const url = `${galleryPath}/${layout.id}`;
  const available = !locked && !change.isPending;
  async function copy() {
    try {
      await navigator.clipboard.writeText(new URL(`/layouts/${layout.id}`, location.origin).href);
      setClipboard("copied");
    } catch {
      setClipboard("copyUnavailable");
    }
  }
  return <article className="panel gallery-card">
    {detail ? <LayoutPreview layout={layout} /> : <Link to="/layouts/$id" params={{ id: layout.id }} search={search}
      state={{ layoutGalleryOrigin: origin }}
      aria-label={t("previewTitle", { name: layout.title })}><LayoutPreview layout={layout} /></Link>}
    <div className="gallery-card-head">
      {detail ? <h1>{layout.title}</h1> : <h2>{layout.title}</h2>}
      <span className="gallery-counts">
        <span>{t(layout.likes === 1 ? "oneLike" : "manyLikes", { count: layout.likes.toLocaleString(locale) })}</span>
        <span>{t("uses", { count: layout.uses.toLocaleString(locale) })}</span>
      </span>
    </div>
    <p>{layout.author} · {t(layout.surface)} · {t(layout.device)}
      {layout.mine && <> · {t("upToDate")}</>}{layout.visibility === "link" && <> · {t("linkOnly")}</>}</p>
    <div className="actions">
      {session.data?.user && <>
        {!layout.mine && <Button variant={layout.in_use ? "outline" : "default"} disabled={!available}
          onClick={() => change.mutate({ url: `${url}/use`, method: layout.in_use ? "DELETE" : "PUT" })}>
          {t(layout.in_use ? "stopUsing" : "useLayout")}
        </Button>}
        <Button variant="outline" disabled={!available} aria-pressed={layout.liked}
          onClick={() => change.mutate({ url: `${url}/like`, method: "PUT", body: { liked: !layout.liked } })}>
          {t(layout.liked ? "unlike" : "like")}
        </Button>
      </>}
      <Button variant="outline" onClick={() => void copy()}>{t("copyLink")}</Button>
    </div>
    {layout.in_use && <p role="status">{t("inUse", { device: t(layout.device), page: t(layout.surface) })}</p>}
    {change.error && <p role="alert"><RequestErrorText error={change.error} /></p>}
    {clipboard && <p role={clipboard === "copied" ? "status" : "alert"}>{t(clipboard)}</p>}
  </article>;
}

export function LayoutGallery({ search, select }: { search: GallerySearch; select: (search: GallerySearch) => void }) {
  const t = useCopy(layoutCopy);
  const session = useSession();
  const cacheScope = session.data?.cache_scope ?? null;
  const scope = cacheScope ?? "guest";
  const origin = useGalleryOrigin(cacheScope);
  const surface = search.surface ?? "overview";
  const sort = search.sort ?? "liked";
  const offset = search.offset ?? 0;
  const filters = new URLSearchParams({ surface, sort, offset: String(offset) });
  if (search.device) filters.set("device", search.device);
  const input = filters.toString();
  const live = useFilteredLiveRead({ path: `${galleryPath}/live`, namespace: galleryKey,
    scope, query: input, enabled: !session.isPending, valid: isGalleryPage, heartbeat: true, sessionBound: true });
  const query = useQuery({
    queryKey: [galleryKey, scope, input],
    queryFn: ({ signal }) => api<GalleryPage>(`${galleryPath}?${input}`, {
      signal, cacheScope, credentials: cacheScope ? "same-origin" : "omit",
    }),
    enabled: ({ state }) => !session.isPending && (!live || state.data === undefined),
    refetchInterval: live ? false : 30000,
  });
  return <div className="stack">
    {origin && <GalleryReturnLink origin={origin} />}
    <div className="page-header">
      <div>
        <h1>{t("gallery")}</h1>
        <p>{t("galleryHelp")}{!session.data?.user && <> <a href="/auth/login">{t("signInGallery")}</a></>}</p>
      </div>
    </div>
    <div className="filter-bar" aria-label={t("filters")} role="group">
      <div className="segmented" role="group" aria-label={t("page")}>
        {(["overview", "roster"] as const).map((value) => (
          <Button key={value} type="button" variant={surface === value ? "default" : "outline"}
            aria-pressed={surface === value}
            onClick={() => select({ ...search, surface: value, offset: undefined })}>{t(value)}</Button>
        ))}
      </div>
      <span className="filter-divider" aria-hidden="true" />
      <div className="segmented" role="group" aria-label={t("screen")}>
        {([undefined, "computer", "phone"] as const).map((value) => (
          <Button key={value ?? "any"} type="button" variant={search.device === value ? "default" : "outline"}
            aria-pressed={search.device === value}
            onClick={() => select({ ...search, device: value, offset: undefined })}>{t(value ?? "anyScreen")}</Button>
        ))}
      </div>
      <span className="filter-divider" aria-hidden="true" />
      <div className="segmented" role="group" aria-label={t("sort")}>
        {(["liked", "newest", "used"] as const).map((value) => (
          <Button key={value} type="button" variant={sort === value ? "default" : "outline"}
            aria-pressed={sort === value}
            onClick={() => select({ ...search, sort: value, offset: undefined })}>{t(value)}</Button>
        ))}
      </div>
    </div>
    {query.error ? <p role="alert"><RequestErrorText error={query.error} /></p> : !query.data ? <p role="status">{t("loadingGallery")}</p>
      : query.data.entries.length ? <div className="layout-gallery-cards">
        {query.data.entries.map((layout) => <GalleryCard key={layout.id} layout={layout} search={search} origin={origin} />)}
      </div> : <p>{t(offset ? "noMore" : "noMatch")}</p>}
    <div className="actions">
      {offset > 0 && <Button variant="outline" onClick={() => select({ ...search, offset: Math.max(0, offset - 24) || undefined })}>{t("previous")}</Button>}
      {query.data?.next_offset != null && <Button variant="outline" onClick={() => select({ ...search, offset: query.data!.next_offset! })}>{t("next")}</Button>}
    </div>
  </div>;
}

export function PublishedLayout({ id, search }: { id: string; search: GallerySearch }) {
  const t = useCopy(layoutCopy);
  const session = useSession();
  const cacheScope = session.data?.cache_scope ?? null;
  const scope = cacheScope ?? "guest";
  const origin = useGalleryOrigin(cacheScope);
  const input = new URLSearchParams({ id }).toString();
  const live = useFilteredLiveRead({ path: `${galleryPath}/publication/live`, namespace: galleryKey,
    scope, query: input, enabled: !session.isPending, valid: isPublication, heartbeat: true, sessionBound: true });
  const query = useQuery({
    queryKey: [galleryKey, scope, input],
    queryFn: async ({ signal }) => {
      try {
        return await api<Publication>(`${galleryPath}/${encodeURIComponent(id)}`, {
          signal, cacheScope, credentials: cacheScope ? "same-origin" : "omit",
        });
      } catch (error) {
        if (error instanceof ApiError && error.status === 404) return null;
        throw error;
      }
    },
    enabled: ({ state }) => !session.isPending && (!live || state.data === undefined),
    refetchInterval: live ? false : 30000,
  });
  return <div className="stack gallery-detail">
    <div className="actions">
      <Link to="/layouts" search={{ ...search, surface: search.surface ?? query.data?.surface }}
        state={{ layoutGalleryOrigin: origin }}>{t("allLayouts")}</Link>
      {origin && <GalleryReturnLink origin={origin} />}
    </div>
    {query.error || query.data === null ? <p role="alert"><RequestErrorText error={query.error ?? unavailable} /></p>
      : !query.data ? <p role="status">{t("loadingOne")}</p>
      : <GalleryCard key={id} layout={query.data} detail search={search} />}
    {!session.data?.user && query.data && <p><a href="/auth/login">{t("signInGallery")}</a></p>}
  </div>;
}
