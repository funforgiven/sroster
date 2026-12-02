import { useEffect, useId, useRef, useState } from "react";
import { Dialog } from "@base-ui/react/dialog";
import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { Button } from "./components/ui/button";
import { LayoutPreview } from "./layout-preview";
import { api } from "./lib/api";
import { galleryPath, useGalleryChange, type OwnPublication, type PublicationPreview,
  type Surface, type Visibility } from "./lib/layout-gallery";
import type { GalleryOrigin, GallerySource } from "./lib/layout-gallery-origin";
import { layoutCopy } from "./lib/layout-copy";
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
type PublicationDraft = PublicationLabels & { publication?: Pick<OwnPublication, "id" | "revision"> };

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
  const [confirm, setConfirm] = useState(false);
  const [drafts, setDrafts] = useState<Partial<Record<Device, PublicationDraft>>>({});
  const [status, setStatus] = useState<"sharingSaved" | "published" | "unpublished">();
  const visibilityHint = useId();
  const session = useSession();
  const t = useCopy(layoutCopy);
  const { locked, change } = useGalleryChange();
  const scope = session.data?.cache_scope ?? "guest";
  const active = open && !!source;
  const wasActive = useRef(false);
  useEffect(() => {
    if (active && !wasActive.current) {
      setDrafts({});
      setScreen(device);
      setStatus(undefined);
      setConfirm(false);
      change.reset();
    }
    wasActive.current = active;
  }, [active, device]);
  const mine = useQuery({
    queryKey: ["layout-gallery", scope, "mine"],
    queryFn: () => api<{ entries: OwnPublication[] }>(`${galleryPath}/mine`),
    enabled: active && !!session.data?.user,
  });
  const preview = useQuery({
    queryKey: ["layout-gallery", scope, "preview", surface, source?.id, screen],
    queryFn: () => {
      const query = new URLSearchParams({ source: source!.id, surface, device: screen });
      return api<PublicationPreview>(`${galleryPath}/preview?${query}`);
    },
    enabled: active && !!session.data?.user,
  });
  const matchesPublication = (entry: OwnPublication) => entry.surface === surface && entry.source === source?.id && entry.device === screen;
  const existing = mine.data?.entries.find(matchesPublication);
  const saving = locked || disabled || change.isPending;
  const draft: PublicationDraft = drafts[screen] ?? {
    title: existing?.title ?? source?.name ?? "",
    author: existing?.author ?? t("community"),
    visibility: existing?.visibility ?? "public",
    publication: existing,
  };
  const { publication, ...labels } = draft;
  const publicPath = publication ? `${galleryPath}/${publication.id}` : galleryPath;
  const previewReady = !!preview.data && !preview.isError && !preview.isFetching;

  function selectScreen(next: Device) {
    setScreen(next);
    setStatus(undefined);
    setConfirm(false);
    change.reset();
  }

  function updateDraft(patch: Partial<PublicationLabels>) {
    setDrafts((previous) => ({ ...previous, [screen]: { ...(previous[screen] ?? draft), ...patch } }));
    setStatus(undefined);
  }

  function saved(message: NonNullable<typeof status>) {
    setDrafts((previous) => {
      const next = { ...previous };
      delete next[screen];
      return next;
    });
    setConfirm(false);
    setStatus(message);
  }

  function reload() {
    change.reset();
    void mine.refetch().then(({ data, isSuccess }) => {
      if (!isSuccess) return;
      const latest = data?.entries.find(matchesPublication);
      setDrafts((previous) => {
        const current = previous[screen]?.publication;
        if (current?.id === latest?.id && current?.revision === latest?.revision) return previous;
        const next = { ...previous };
        delete next[screen];
        return next;
      });
    });
    void preview.refetch();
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
        {preview.error ? <p role="alert"><RequestErrorText error={preview.error} /></p> : preview.data
          ? <LayoutPreview layout={preview.data} label={t("devicePreview", { device: t(screen) })} />
          : <p role="status">{t("loadingPreview")}</p>}
        {mine.error ? <p role="alert"><RequestErrorText error={mine.error} /></p> : !mine.data ? <p role="status">{t("loadingSharing")}</p> : (
          <form className="stack" onSubmit={(event) => {
            event.preventDefault();
            if (saving || confirm || (!publication && !previewReady)) return;
            change.mutate({ url: publicPath, method: publication ? "PUT" : "POST",
              body: publication ? { ...labels, revision: publication.revision } : {
                ...labels, source: source.id, surface, device: screen, source_version: preview.data?.source_version,
              },
            }, { onSuccess: () => saved(publication ? "sharingSaved" : "published") });
          }}>
            <label>{t("title")} <input name="title" required maxLength={80} disabled={saving} value={draft.title}
              onChange={(event) => updateDraft({ title: event.target.value })} /></label>
            <label>{t("author")} <input name="author" required maxLength={80} disabled={saving} value={draft.author}
              onChange={(event) => updateDraft({ author: event.target.value })} /></label>
            <label>{t("visibility")} <select name="visibility" value={draft.visibility} disabled={saving} aria-describedby={visibilityHint}
              onChange={(event) => updateDraft({ visibility: event.target.value === "link" ? "link" : "public" })}>
              <option value="public">{t("public")}</option><option value="link">{t("linkOnly")}</option>
            </select></label>
            <p id={visibilityHint}>{t(draft.visibility === "public" ? "publicHelp" : "linkHelp")}</p>
            <div className="actions">
              <Button type="submit" disabled={saving || confirm || (!publication && !previewReady)}>
                {t(publication ? "saveSharing" : "shareLayout")}
              </Button>
              {existing && existing.id === publication?.id && <>
                <Link to="/layouts/$id" params={{ id: existing.id }} search={{ surface }}>{t("openShared")}</Link>
                <Button type="button" variant="outline" disabled={saving} onClick={() => {
                  if (!confirm) setConfirm(true);
                  else change.mutate({ url: publicPath, method: "DELETE" }, { onSuccess: () => saved("unpublished") });
                }}>{t(confirm ? "confirmStop" : "stopSharing")}</Button>
                {confirm && <Button type="button" variant="outline" disabled={saving} onClick={() => setConfirm(false)}>{t("cancel")}</Button>}
              </>}
            </div>
            {confirm && <p>{t("stopHelp")}</p>}
          </form>
        )}
        {change.error && <p role="alert"><RequestErrorText error={change.error} /></p>}
        {status && <p role="status">{t(status)}</p>}
        <div className="actions">
          {(change.error || preview.error || mine.error) && <Button variant="outline" onClick={reload}>{t("reloadSharing")}</Button>}
          <Dialog.Close render={<Button variant="outline" disabled={change.isPending} />}>{t("close")}</Dialog.Close>
        </div>
      </Dialog.Popup>
    </Dialog.Portal>}
  </Dialog.Root>;
}
