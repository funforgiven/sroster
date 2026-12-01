import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { Button } from "./components/ui/button";
import { LayoutPreview } from "./layout-preview";
import { api } from "./lib/api";
import {
  galleryPath, sortNames, surfaceNames, useGalleryChange,
  type GallerySearch, type Publication, type Sort, type Surface,
} from "./lib/layout-gallery";
import { deviceNames } from "./lib/overview-layouts";
import { useSession } from "./lib/session";
import { RequestErrorText } from "./request-error-text";

function GalleryCard({ layout, detail, search }: { layout: Publication; detail?: boolean; search: GallerySearch }) {
  const session = useSession();
  const { locked, change } = useGalleryChange();
  const [clipboard, setClipboard] = useState<{ copied: boolean; message: string }>();
  const url = `${galleryPath}/${layout.id}`;
  const available = !locked && !change.isPending;
  async function copy() {
    try {
      await navigator.clipboard.writeText(new URL(`/layouts/${layout.id}`, location.origin).href);
      setClipboard({ copied: true, message: "Layout link copied." });
    } catch {
      setClipboard({ copied: false, message: "Clipboard unavailable. Copy the URL from the layout page." });
    }
  }
  return <article className="panel gallery-card">
    {detail ? <LayoutPreview layout={layout} /> : <Link to="/layouts/$id" params={{ id: layout.id }} search={search}
      aria-label={`Preview ${layout.title}`}><LayoutPreview layout={layout} /></Link>}
    <div className="gallery-card-head">
      {detail ? <h1>{layout.title}</h1> : <h2>{layout.title}</h2>}
      <span className="gallery-counts">
        <span>{layout.likes.toLocaleString()} likes</span>
        <span>{layout.uses.toLocaleString()} using</span>
      </span>
    </div>
    <p>{layout.author} · {surfaceNames[layout.surface]} · {deviceNames[layout.device]}
      {layout.mine && " · Your layout is up to date"}{layout.visibility === "link" && " · Link only"}</p>
    <div className="actions">
      {session.data?.user && <>
        {!layout.mine && <Button variant={layout.in_use ? "outline" : "default"} disabled={!available}
          onClick={() => change.mutate({ url: `${url}/use`, method: layout.in_use ? "DELETE" : "PUT" })}>
          {layout.in_use ? "Stop using" : "Use this layout"}
        </Button>}
        <Button variant="outline" disabled={!available} aria-pressed={layout.liked}
          onClick={() => change.mutate({ url: `${url}/like`, method: "PUT", body: { liked: !layout.liked } })}>
          {layout.liked ? "Unlike" : "Like"}
        </Button>
      </>}
      <Button variant="outline" onClick={() => void copy()}>Copy link</Button>
    </div>
    {layout.in_use && <p role="status">In use on your {deviceNames[layout.device].toLowerCase()} · {surfaceNames[layout.surface]}</p>}
    {change.error && <p role="alert"><RequestErrorText error={change.error} /></p>}
    {clipboard && <p role={clipboard.copied ? "status" : "alert"}>{clipboard.message}</p>}
  </article>;
}

export function LayoutGallery({ search, select }: { search: GallerySearch; select: (search: GallerySearch) => void }) {
  const session = useSession();
  const scope = session.data?.cache_scope ?? "guest";
  const surface = search.surface ?? "overview";
  const sort = search.sort ?? "liked";
  const offset = search.offset ?? 0;
  const filters = new URLSearchParams({ surface, sort, offset: String(offset) });
  if (search.device) filters.set("device", search.device);
  const query = useQuery({
    queryKey: ["layout-gallery", scope, surface, search.device, sort, offset],
    queryFn: () => api<{ entries: Publication[]; next_offset: number | null }>(`${galleryPath}?${filters}`),
    enabled: !session.isPending, refetchInterval: 30000,
  });
  return <div className="stack">
    <div className="page-header">
      <div>
        <h1>Layouts gallery</h1>
        <p>Browse layouts for the Characters page and character Overview.
          {!session.data?.user && <> <a href="/auth/login">Sign in</a> to use or like a layout.</>}</p>
      </div>
    </div>
    <div className="filter-bar" aria-label="Layout filters" role="group">
      <div className="segmented" role="group" aria-label="Page">
        {(Object.entries(surfaceNames) as [Surface, string][]).map(([value, name]) => (
          <Button key={value} type="button" variant={surface === value ? "default" : "outline"}
            aria-pressed={surface === value}
            onClick={() => select({ ...search, surface: value, offset: undefined })}>{name}</Button>
        ))}
      </div>
      <span className="filter-divider" aria-hidden="true" />
      <div className="segmented" role="group" aria-label="Screen">
        {([
          [undefined, "Any screen"],
          ["computer", "Computer"],
          ["phone", "Phone"],
        ] as const).map(([value, name]) => (
          <Button key={name} type="button" variant={search.device === value ? "default" : "outline"}
            aria-pressed={search.device === value}
            onClick={() => select({ ...search, device: value, offset: undefined })}>{name}</Button>
        ))}
      </div>
      <span className="filter-divider" aria-hidden="true" />
      <div className="segmented" role="group" aria-label="Sort">
        {(Object.entries(sortNames) as [Sort, string][]).map(([value, name]) => (
          <Button key={value} type="button" variant={sort === value ? "default" : "outline"}
            aria-pressed={sort === value}
            onClick={() => select({ ...search, sort: value, offset: undefined })}>{name}</Button>
        ))}
      </div>
    </div>
    {query.error ? <p role="alert"><RequestErrorText error={query.error} /></p> : !query.data ? <p role="status">Loading layouts…</p>
      : query.data.entries.length ? <div className="layout-gallery-cards">
        {query.data.entries.map((layout) => <GalleryCard key={layout.id} layout={layout} search={search} />)}
      </div> : <p>{offset ? "No more layouts match these filters." : "No published layouts match these filters."}</p>}
    <div className="actions">
      {offset > 0 && <Button variant="outline" onClick={() => select({ ...search, offset: Math.max(0, offset - 24) || undefined })}>Previous</Button>}
      {query.data?.next_offset != null && <Button variant="outline" onClick={() => select({ ...search, offset: query.data!.next_offset! })}>Next</Button>}
    </div>
  </div>;
}

export function PublishedLayout({ id, search }: { id: string; search: GallerySearch }) {
  const session = useSession();
  const scope = session.data?.cache_scope ?? "guest";
  const query = useQuery({
    queryKey: ["layout-gallery", scope, "publication", id],
    queryFn: () => api<Publication>(`${galleryPath}/${encodeURIComponent(id)}`),
    enabled: !session.isPending, refetchInterval: 30000,
  });
  return <div className="stack gallery-detail">
    <Link to="/layouts" search={{ ...search, surface: search.surface ?? query.data?.surface }}>All layouts</Link>
    {query.error ? <p role="alert"><RequestErrorText error={query.error} /></p> : !query.data ? <p role="status">Loading layout…</p>
      : <GalleryCard key={id} layout={query.data} detail search={search} />}
    {!session.data?.user && query.data && <p><a href="/auth/login">Sign in</a> to use or like this layout.</p>}
  </div>;
}
