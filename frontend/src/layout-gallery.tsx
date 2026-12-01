import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { Button } from "./components/ui/button";
import { PageTour } from "./guided-tours";
import { titles as rosterTitles } from "./dashboard-grid";
import { api } from "./lib/api";
import {
  galleryPath, sortNames, surfaceNames, useGalleryChange,
  type GallerySearch, type Publication, type Sort, type Surface,
} from "./lib/layout-gallery";
import { deviceNames, titles as overviewTitles } from "./lib/overview-layouts";
import { useSession } from "./lib/session";

function LayoutPreview({ layout }: { layout: Publication }) {
  const grid = layout.surface === "roster"
    ? { ...layout.board.grid, blocks: layout.board.grid.blocks.map((block) => ({ ...block, title: rosterTitles[block.kind] })) }
    : layout.board.grid && { ...layout.board.grid, blocks: layout.board.grid.blocks.map((block) => ({ ...block, title: overviewTitles[block.kind] })) };
  if (grid?.mode === "advanced") {
    const cells = grid.blocks.filter((block) => block.visible);
    if (cells.length === 0) return <p className="layout-preview">All blocks hidden</p>;
    const rows = Math.max(...cells.map((block) => block.y + block.height));
    return <div className="layout-preview advanced" aria-label="Layout preview"
      style={{ gridTemplateRows: `repeat(${rows}, minmax(0, 1fr))` }}>
      {cells.map((block) => <span key={block.kind} title={block.title} style={{
        gridColumn: `${block.x + 1} / span ${block.width}`,
        gridRow: `${block.y + 1} / span ${block.height}`,
      }}>{block.title}</span>)}
    </div>;
  }
  const blocks = (layout.surface === "roster"
    ? layout.board.blocks.map((block) => ({ ...block, title: rosterTitles[block.kind] }))
    : layout.board.blocks.map((block) => ({ ...block, title: overviewTitles[block.kind] })))
    .filter((block) => block.visible);
  return <div className="layout-preview" aria-label="Layout preview">
    {blocks.length ? blocks.map((block) => <span key={block.kind} style={{ gridColumn: `span ${block.width}` }}>
      {block.title}
    </span>) : <p>All blocks hidden</p>}
  </div>;
}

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
    {detail ? <h1>{layout.title}</h1> : <h2>{layout.title}</h2>}
    <p>{layout.author} · {surfaceNames[layout.surface]} · {deviceNames[layout.device]}</p>
    <p>{layout.likes.toLocaleString()} likes · Used by {layout.uses.toLocaleString()}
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
    {change.error && <p role="alert">{change.error.message}</p>}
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
    <h1>Layouts gallery</h1>
    <PageTour tour="layouts" />
    <p>Browse layouts for the Characters page and character Overview.
      {!session.data?.user && <> <a href="/auth/login">Sign in</a> to use or like a layout.</>}</p>
    <div className="actions" aria-label="Layout filters" role="group">
      <label>Page <select value={surface} onChange={(event) => select({ ...search, surface: event.target.value as Surface, offset: undefined })}>
        {Object.entries(surfaceNames).map(([value, name]) => <option key={value} value={value}>{name}</option>)}
      </select></label>
      <label>Screen <select value={search.device ?? ""} onChange={(event) => {
        const device = event.target.value;
        select({ ...search, device: device === "computer" || device === "phone" ? device : undefined, offset: undefined });
      }}>
        <option value="">Any screen</option><option value="computer">Computer</option><option value="phone">Phone</option>
      </select></label>
      <label>Sort <select value={sort} onChange={(event) => select({ ...search, sort: event.target.value as Sort, offset: undefined })}>
        {Object.entries(sortNames).map(([value, name]) => <option key={value} value={value}>{name}</option>)}
      </select></label>
    </div>
    {query.error ? <p role="alert">{query.error.message}</p> : !query.data ? <p role="status">Loading layouts…</p>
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
    {query.error ? <p role="alert">{query.error.message}</p> : !query.data ? <p role="status">Loading layout…</p>
      : <GalleryCard key={id} layout={query.data} detail search={search} />}
    {!session.data?.user && query.data && <p><a href="/auth/login">Sign in</a> to use or like this layout.</p>}
  </div>;
}
