import { useEffect, useId, useRef, useState } from "react";
import { Dialog } from "@base-ui/react/dialog";
import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { Button } from "./components/ui/button";
import { LayoutPreview } from "./layout-preview";
import { api, ApiError, readableQueryData } from "./lib/api";
import { galleryPath, useGalleryChange, type OwnPublication, type PublicationPreview,
  type Surface, type Visibility } from "./lib/layout-gallery";
import type { GalleryOrigin, GallerySource } from "./lib/layout-gallery-origin";
import { layoutCopy } from "./lib/layout-copy";
import { useLiveView } from "./lib/live-views";
import { useCopy } from "./lib/locale";
import type { Device } from "./lib/overview-layouts";
import { useSession } from "./lib/session";
import { RequestErrorText } from "./request-error-text";

function useGalleryLaunch(source: GallerySource) {
  const scope = useSession(false).data?.cache_scope;
  const origin: GalleryOrigin | undefined = scope ? { ...source, scope } : undefined;
  return {
    search: { surface: source.page === "preferences" ? source.surface : source.page },
    state: { layoutGalleryOrigin: origin },
  };
}

export function BrowseLayouts({ source, onClick }: { source: GallerySource; onClick?: () => void }) {
  const t = useCopy(layoutCopy);
  const launch = useGalleryLaunch(source);
  return <Link to="/layouts" {...launch} onClick={onClick}>{t("gallery")}</Link>;
}

export function StopUsingLayout({ id, source, disabled = false, onStop }: {
  id: string; source: GallerySource; disabled?: boolean; onStop?: () => void;
}) {
  const t = useCopy(layoutCopy);
  const { locked, change } = useGalleryChange();
  const launch = useGalleryLaunch(source);
  return <>
    <Button variant="outline" disabled={disabled || locked || change.isPending}
      onClick={() => change.mutate({ url: `${galleryPath}/${id}/use`, method: "DELETE" }, { onSuccess: onStop })}>
      {t("stopUsing")}
    </Button>
    <Link to="/layouts/$id" params={{ id }} {...launch}>{t("viewShared")}</Link>
    {change.error && <span role="alert"><RequestErrorText error={change.error} /></span>}
  </>;
}

type PublicationLabels = { title: string; author: string; visibility: Visibility };
type PublicationDraft = { labels: Partial<PublicationLabels>; basis: string };

export function ShareLayout({
  source, surface, device, disabled = false, open: controlledOpen, onOpenChange, showTrigger = true,
}: {
  source?: { id: string; name: string }; surface: Surface; device: Device; disabled?: boolean;
  open?: boolean; onOpenChange?: (open: boolean) => void; showTrigger?: boolean;
}) {
  const [internalOpen, setInternalOpen] = useState(false);
  const open = controlledOpen ?? internalOpen;
  const setOpen = (next: boolean) => {
    if (controlledOpen === undefined) setInternalOpen(next);
    onOpenChange?.(next);
  };
  const [screen, setScreen] = useState(device);
  const [confirmation, setConfirmation] = useState<string | null>(null);
  const [drafts, setDrafts] = useState<Partial<Record<string, PublicationDraft>>>({});
  const [status, setStatus] = useState<"sharingSaved" | "published" | "unpublished">();
  const visibilityHint = useId();
  const session = useSession();
  const t = useCopy(layoutCopy);
  const { locked, change } = useGalleryChange();
  const cacheScope = session.data?.cache_scope ?? null;
  const scope = cacheScope ?? "guest";
  const active = open && !!source;
  const wasActive = useRef(false);
  useEffect(() => {
    if (active && !wasActive.current) {
      setDrafts({});
      setScreen(device);
      setStatus(undefined);
      setConfirmation(null);
      change.reset();
    }
    wasActive.current = active;
  }, [active, device]);
  const previewKey = ["layout-gallery", scope, "preview", surface, source?.id, screen];
  const canRead = active && !!session.data?.user;
  const live = useLiveView({ topic: "layout_publication_preview", surface, source: source?.id ?? "", device: screen },
    previewKey, canRead, { cacheNull: true });
  const preview = useQuery({
    queryKey: previewKey,
    queryFn: async ({ signal }) => {
      const query = new URLSearchParams({ source: source!.id, surface, device: screen });
      try {
        return await api<PublicationPreview>(`${galleryPath}/preview?${query}`, { signal, cacheScope });
      } catch (error) {
        if (error instanceof ApiError && error.status === 404) return null;
        throw error;
      }
    },
    enabled: canRead && !live,
    refetchInterval: live ? false : 10_000,
    gcTime: 0,
  });
  const layout = readableQueryData(preview);
  const legacy = !!layout && !Object.hasOwn(layout, "publication");
  const mine = useQuery({
    queryKey: ["layout-gallery", scope, "mine"],
    queryFn: ({ signal }) => api<{ entries: OwnPublication[] }>(`${galleryPath}/mine`, { signal, cacheScope }),
    enabled: canRead && legacy,
    refetchInterval: legacy ? 10_000 : false,
  });
  const matchesPublication = (entry: OwnPublication) => entry.surface === surface && entry.source === source?.id && entry.device === screen;
  const ownLayouts = readableQueryData(mine);
  const publication = legacy ? ownLayouts?.entries.find(matchesPublication) : layout?.publication;
  const readError = preview.error ?? (legacy ? mine.error : null);
  const draftKey = JSON.stringify([scope, surface, source?.id, screen]);
  const basis = layout && (!legacy || ownLayouts)
    ? JSON.stringify([draftKey, layout.source_version, publication?.id, publication?.revision]) : null;
  const draft = drafts[draftKey];
  const confirm = confirmation !== null;
  const stale = (draft !== undefined && draft.basis !== basis) || (confirm && confirmation !== basis);
  const saving = locked || disabled || change.isPending;
  const labels: PublicationLabels = {
    title: publication?.title ?? source?.name ?? "",
    author: publication?.author ?? t("community"),
    visibility: publication?.visibility ?? "public",
    ...draft?.labels,
  };
  const publicPath = publication ? `${galleryPath}/${publication.id}` : galleryPath;
  const openingPreview = preview.isFetching && !preview.isFetchedAfterMount;
  const openingPublications = legacy && mine.isFetching && !mine.isFetchedAfterMount;
  const canWrite = !saving && !stale && basis !== null && !readError && !openingPreview && !openingPublications;

  function selectScreen(next: Device) {
    setScreen(next);
    setStatus(undefined);
    setConfirmation(null);
    change.reset();
  }

  function updateDraft(patch: Partial<PublicationLabels>) {
    if (basis === null) return;
    setDrafts((previous) => ({ ...previous, [draftKey]: {
      basis: previous[draftKey]?.basis ?? basis, labels: { ...previous[draftKey]?.labels, ...patch },
    } }));
    setStatus(undefined);
  }

  function saved(message: NonNullable<typeof status>) {
    setDrafts((previous) => {
      const next = { ...previous };
      delete next[draftKey];
      return next;
    });
    setConfirmation(null);
    setStatus(message);
  }

  function reload() {
    change.reset();
    if (legacy) void mine.refetch();
    void preview.refetch();
  }

  function reviewLatest() {
    if (basis === null || saving) return;
    if (draft) setDrafts((previous) => ({ ...previous, [draftKey]: { ...draft, basis } }));
    setConfirmation(null);
    change.reset();
  }

  return <Dialog.Root open={active} onOpenChange={(next) => {
    if (change.isPending) return;
    if (next) {
      setDrafts({});
      selectScreen(device);
    }
    setOpen(next);
  }}>
    {showTrigger && <Dialog.Trigger render={<Button variant="outline" disabled={!source || disabled || locked} />}>
      {t("shareTrigger")}
    </Dialog.Trigger>}
    {source && <Dialog.Portal>
      <Dialog.Backdrop className="pin-backdrop" />
      <Dialog.Popup className="panel pin-dialog layout-sharing-dialog stack">
        <Dialog.Title>{t("shareTitle", { name: source.name })}</Dialog.Title>
        <Dialog.Description>{t(surface)}</Dialog.Description>
        <label>{t("madeFor")} <select value={screen} disabled={saving} onChange={(event) => {
          selectScreen(event.target.value === "phone" ? "phone" : "computer");
        }}>
          <option value="computer">{t("computer")}</option><option value="phone">{t("phone")}</option>
        </select></label>
        {!layout && readError ? <p role="alert"><RequestErrorText error={readError} /></p> : layout
          ? <LayoutPreview layout={layout} label={t("devicePreview", { device: t(screen) })} />
          : layout === null ? <p role="status">{t("sourceUnavailable")}</p>
          : <p role="status">{t("loadingPreview")}</p>}
        {legacy && !ownLayouts && (readError ? <p role="alert"><RequestErrorText error={readError} /></p> : <p role="status">{t("loadingSharing")}</p>)}
        {basis !== null && (
          <form className="stack" noValidate onSubmit={(event) => {
            event.preventDefault();
            if (!canWrite || confirm) return;
            change.mutate({ url: publicPath, method: publication ? "PUT" : "POST",
              body: publication ? { ...labels, revision: publication.revision } : {
                ...labels, source: source.id, surface, device: screen, source_version: layout?.source_version,
              },
            }, { onSuccess: () => saved(publication ? "sharingSaved" : "published") });
          }}>
            <label>{t("title")} <input name="title" required disabled={saving} value={labels.title}
              onChange={(event) => updateDraft({ title: event.target.value })} /></label>
            <label>{t("author")} <input name="author" required disabled={saving} value={labels.author}
              onChange={(event) => updateDraft({ author: event.target.value })} /></label>
            <label>{t("visibility")} <select name="visibility" value={labels.visibility} disabled={saving} aria-describedby={visibilityHint}
              onChange={(event) => updateDraft({ visibility: event.target.value === "link" ? "link" : "public" })}>
              <option value="public">{t("public")}</option><option value="link">{t("linkOnly")}</option>
            </select></label>
            <p id={visibilityHint}>{t(labels.visibility === "public" ? "publicHelp" : "linkHelp")}</p>
            {stale && <p role="status">{t("sharingChanged")}</p>}
            <div className="actions">
              <Button type="submit" variant={stale || confirm ? "outline" : "default"} disabled={!canWrite || confirm}>
                {t(publication ? "saveSharing" : "shareLayout")}
              </Button>
              {stale && <Button type="button" disabled={saving} onClick={reviewLatest}>{t("reviewLatestSharing")}</Button>}
              {publication && <>
                <Link to="/layouts/$id" params={{ id: publication.id }} search={{ surface }}>{t("openShared")}</Link>
                <Button type="button" variant={confirm ? "destructive" : "outline"} disabled={!canWrite} onClick={() => {
                  if (!confirm) setConfirmation(basis);
                  else change.mutate({ url: `${publicPath}?revision=${publication.revision}`, method: "DELETE" },
                    { onSuccess: () => saved("unpublished") });
                }}>{t(confirm ? "confirmStop" : "stopSharing")}</Button>
                {confirm && <Button type="button" variant="outline" disabled={saving} onClick={() => setConfirmation(null)}>{t("cancel")}</Button>}
              </>}
            </div>
            {confirm && <p>{t("stopHelp")}</p>}
          </form>
        )}
        {change.error && <p role="alert"><RequestErrorText error={change.error} /></p>}
        {status && <p role="status">{t(status)}</p>}
        <div className="actions">
          {(change.error || (basis === null && readError)) && <Button variant="outline" onClick={reload}>{t("reloadSharing")}</Button>}
          <Dialog.Close render={<Button variant="outline" disabled={change.isPending} />}>{t("close")}</Dialog.Close>
        </div>
      </Dialog.Popup>
    </Dialog.Portal>}
  </Dialog.Root>;
}
