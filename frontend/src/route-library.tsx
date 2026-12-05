import { useState } from "react";
import { Dialog } from "@base-ui/react/dialog";
import { skipToken, useQuery, useMutation, useQueryClient } from "@tanstack/react-query";
import { Trash2, X } from "lucide-react";
import { readableQueryData, api, post } from "./lib/api";
import { useLiveView } from "./lib/live-views";
import { Button } from "./components/ui/button";
import { useCopy, useLocale } from "./lib/locale";
import { routeCopy } from "./lib/route-copy";
import { useSession } from "./lib/session";
import { RequestErrorText } from "./request-error-text";

type Entry = { id: number; name: string; created_at: number };
type Library = { server: string; scripts: Entry[] };
export type FareSource = { calculation: string } | { library: number };

export function useRouteLibrary(character: number, enabled = true) {
  const cacheScope = useSession(false).data?.cache_scope;
  const queryKey = ["route-library", cacheScope, character];
  const observe = enabled && !!cacheScope;
  const live = useLiveView({ topic: "route_library", character }, queryKey, observe);
  return useQuery({
    queryKey,
    meta: { characterAccess: true },
    queryFn: observe ? ({ signal }) => api<Library>(`/api/characters/${character}/routes`, { signal, cacheScope }) : skipToken,
    enabled: observe,
    refetchInterval: live ? false : 15000,
    refetchOnWindowFocus: !live,
  });
}

export function SaveRouteDialog({
  open,
  onOpenChange,
  character,
  script,
  fareSource,
  canSave,
  busy,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  character: number;
  script: string;
  fareSource?: FareSource;
  canSave: boolean;
  busy: boolean;
}) {
  const locale = useLocale();
  const t = useCopy(routeCopy);
  const session = useSession(false);
  const csrf = session.data?.csrf_token ?? "";
  const cacheScope = session.data?.cache_scope;
  const editable = !!cacheScope && !!csrf && !session.data?.user?.locked;
  const [name, setName] = useState("");
  const cache = useQueryClient();
  const url = `/api/characters/${character}/routes`;
  const save = useMutation({
    mutationFn: () => post<Entry>(url, csrf, { name: name.trim(), script, fare_source: fareSource }, { cacheScope }),
    onSuccess: async () => {
      setName("");
      await cache.invalidateQueries({ queryKey: ["route-library", cacheScope] });
    },
  });
  const pending = save.isPending || busy;

  return (
    <Dialog.Root
      open={open}
      onOpenChange={(next) => {
        onOpenChange(next);
        if (!next) save.reset();
      }}
    >
      <Dialog.Portal>
        <Dialog.Backdrop className="pin-backdrop" />
        <Dialog.Popup className="panel pin-dialog route-dialog stack" lang={locale}>
          <div className="row">
            <Dialog.Title>{t("saveScript")}</Dialog.Title>
            <Dialog.Close render={<Button type="button" size="icon-sm" variant="ghost" aria-label={t("close")} />}>
              <X aria-hidden="true" />
            </Dialog.Close>
          </div>
          <form
            className="stack"
            onSubmit={(event) => {
              event.preventDefault();
              if (!editable || pending || !canSave || !name.trim()) return;
              save.mutate();
            }}
          >
            <label className="stack">
              <span>{t("scriptName")}</span>
              <input
                value={name}
                maxLength={80}
                disabled={!editable || pending}
                autoFocus
                onChange={(event) => {
                  setName(event.target.value);
                  save.reset();
                }}
              />
            </label>
            {save.isSuccess && <p role="status">{t("scriptSaved")}</p>}
            {save.error && <p role="alert"><RequestErrorText error={save.error} /></p>}
            <div className="actions">
              <Button type="submit" disabled={!editable || pending || !canSave || !name.trim()}>
                {t("saveScript")}
              </Button>
              <Dialog.Close render={<Button type="button" variant="outline" />}>
                {t("close")}
              </Dialog.Close>
            </div>
          </form>
        </Dialog.Popup>
      </Dialog.Portal>
    </Dialog.Root>
  );
}

export function LoadRouteDialog({
  open,
  onOpenChange,
  character,
  busy,
  loadError,
  onLoad,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  character: number;
  busy: boolean;
  loadError: Error | null;
  onLoad: (id: number) => void;
}) {
  const locale = useLocale();
  const t = useCopy(routeCopy);
  const session = useSession(false);
  const csrf = session.data?.csrf_token ?? "";
  const cacheScope = session.data?.cache_scope;
  const editable = !!cacheScope && !!csrf && !session.data?.user?.locked;
  const [confirmId, setConfirmId] = useState<number | null>(null);
  const cache = useQueryClient();
  const url = `/api/characters/${character}/routes`;
  const library = useRouteLibrary(character, open);
  const remove = useMutation({
    mutationFn: (id: number) =>
      api<void>(`${url}/${id}`, {
        method: "DELETE",
        headers: { "X-CSRF-Token": csrf },
        cacheScope,
      }),
    onSuccess: async () => {
      setConfirmId(null);
      await cache.invalidateQueries({ queryKey: ["route-library", cacheScope] });
    },
  });
  const data = readableQueryData(library);
  const pending = remove.isPending || busy || !!library.error;
  const error = remove.error || (!data && library.error) || loadError;

  return (
    <Dialog.Root
      open={open}
      onOpenChange={(next) => {
        onOpenChange(next);
        if (!next) {
          setConfirmId(null);
          remove.reset();
        }
      }}
    >
      <Dialog.Portal>
        <Dialog.Backdrop className="pin-backdrop" />
        <Dialog.Popup className="panel pin-dialog route-dialog stack" lang={locale}>
          <div className="row">
            <Dialog.Title>{t("savedScripts")}</Dialog.Title>
            <Dialog.Close render={<Button type="button" size="icon-sm" variant="ghost" aria-label={t("close")} />}>
              <X aria-hidden="true" />
            </Dialog.Close>
          </div>
          {data && <p className="muted">{t("serverScripts", { server: data.server })}</p>}
          {library.isPending && <p role="status">{t("loadingScripts")}</p>}
          {data && !data.scripts.length && <p className="muted">{t("noScripts")}</p>}
          {!!data?.scripts.length && (
            <ul className="divided-list route-library-list">
              {data.scripts.map((entry) => (
                <li key={entry.id} className="row">
                  <div className="route-library-entry">
                    <strong>{entry.name}</strong>
                    <small className="muted">
                      <time dateTime={new Date(entry.created_at * 1000).toISOString()}>
                        {new Date(entry.created_at * 1000).toLocaleDateString(locale)}
                      </time>
                    </small>
                  </div>
                  <div className="actions">
                    {confirmId === entry.id ? (
                      <>
                        <Button
                          type="button"
                          size="sm"
                          variant="destructive"
                          disabled={pending || !editable}
                          onClick={() => remove.mutate(entry.id)}
                        >
                          {t("confirmDelete")}
                        </Button>
                        <Button
                          type="button"
                          size="sm"
                          variant="outline"
                          disabled={pending}
                          onClick={() => setConfirmId(null)}
                        >
                          {t("cancel")}
                        </Button>
                      </>
                    ) : (
                      <>
                        <Button
                          type="button"
                          size="sm"
                          variant="outline"
                          disabled={pending}
                          onClick={() => {
                            setConfirmId(null);
                            remove.reset();
                            onLoad(entry.id);
                          }}
                        >
                          {t("load")}
                        </Button>
                        {editable && (
                          <Button
                            type="button"
                            size="icon-sm"
                            variant="ghost"
                            disabled={pending}
                            aria-label={t("deleteNamedScript", { name: entry.name })}
                            onClick={() => {
                              remove.reset();
                              setConfirmId(entry.id);
                            }}
                          >
                            <Trash2 aria-hidden="true" />
                          </Button>
                        )}
                      </>
                    )}
                  </div>
                </li>
              ))}
            </ul>
          )}
          {remove.isSuccess && <p role="status">{t("scriptDeleted")}</p>}
          {error && <p role="alert"><RequestErrorText error={error} /></p>}
        </Dialog.Popup>
      </Dialog.Portal>
    </Dialog.Root>
  );
}

export function PasteRouteDialog({
  open,
  onOpenChange,
  script,
  onChange,
  onSubmit,
  onClear,
  busy,
  error,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  script: string;
  onChange: (value: string) => void;
  onSubmit: () => void;
  onClear: () => void;
  busy: boolean;
  error?: Error | null;
}) {
  const locale = useLocale();
  const t = useCopy(routeCopy);
  const session = useSession(false);

  return (
    <Dialog.Root open={open} onOpenChange={onOpenChange}>
      <Dialog.Portal>
        <Dialog.Backdrop className="pin-backdrop" />
        <Dialog.Popup className="panel pin-dialog route-dialog stack" lang={locale}>
          <div className="row">
            <Dialog.Title>{t("pasteScript")}</Dialog.Title>
            <Dialog.Close render={<Button type="button" size="icon-sm" variant="ghost" aria-label={t("close")} />}>
              <X aria-hidden="true" />
            </Dialog.Close>
          </div>
          <p className="muted">{t("pasteHelp")}</p>
          <form
            className="stack"
            onSubmit={(event) => {
              event.preventDefault();
              onSubmit();
            }}
          >
            <label className="stack">
              <span className="sr-only">{t("botScript")}</span>
              <textarea
                value={script}
                rows={8}
                maxLength={65536}
                disabled={busy}
                autoFocus
                onChange={(event) => onChange(event.target.value)}
                placeholder={"walk,6434,1096,-32\nwait,1000\nwalk,168,97,988,1195,-32"}
              />
            </label>
            {error && <p role="alert"><RequestErrorText error={error} /></p>}
            <div className="actions">
              <Button type="submit" disabled={!script.trim() || busy || !session.data?.csrf_token || !session.data.cache_scope}>
                {t("showOnMap")}
              </Button>
              {script && (
                <Button type="button" variant="outline" disabled={busy} onClick={onClear}>
                  {t("clearScript")}
                </Button>
              )}
              <Dialog.Close render={<Button type="button" variant="outline" />}>
                {t("close")}
              </Dialog.Close>
            </div>
          </form>
        </Dialog.Popup>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
