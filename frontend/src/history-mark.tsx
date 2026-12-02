import { Dialog } from "@base-ui/react/dialog";
import { useId, useRef, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { api, post } from "./lib/api";
import { historyCopy } from "./lib/history-copy";
import { historyMarkDraftKey, historyMarkScopeMatches, historyMarkTargetIds } from "./lib/history-mark";
import { useLiveView } from "./lib/live-views";
import { useCopy, useLocale } from "./lib/locale";
import { useSession } from "./lib/session";
import { Button } from "./components/ui/button";
import { RequestErrorText } from "./request-error-text";

export type Mark = {
  id: string;
  name: string;
  at: number;
  characters: { id: number; name: string; server: string }[];
};

type MarkTarget = Mark["characters"][number];
type SavedMark = Pick<Mark, "id" | "name" | "at">;

export function useHistoryMarks(active: boolean) {
  const scope = useSession().data?.cache_scope ?? null;
  const queryKey = ["history-marks", scope];
  const enabled = active && scope !== null;
  const live = useLiveView({ topic: "history_marks" }, queryKey, enabled);
  return useQuery({
    queryKey,
    queryFn: ({ signal }) => api<{ marks: Mark[] }>("/api/history/marks", { signal }),
    meta: { characterAccess: true },
    enabled,
    refetchInterval: enabled && !live ? 10000 : false,
    refetchOnWindowFocus: !live,
  });
}

function MarkLink({ mark, onView }: { mark: SavedMark; onView?: (id: string) => void }) {
  const t = useCopy(historyCopy);
  const label = t("viewSinceMark", { name: mark.name });
  return onView ? <Button variant="link" onClick={() => onView(mark.id)}>{label}</Button>
    : <Link to="/history" search={{ mark: mark.id }}>{label}</Link>;
}

export function HistoryMarkEditor({ targets, csrf, draftKey, canSave = true, onCancel, onSaved }: {
  targets: readonly MarkTarget[];
  csrf: string;
  draftKey: ReturnType<typeof historyMarkDraftKey>;
  canSave?: boolean;
  onCancel: () => void;
  onSaved?: (mark: SavedMark) => void;
}) {
  const t = useCopy(historyCopy);
  const inputId = useId();
  const nameField = useRef<HTMLInputElement>(null);
  const cache = useQueryClient();
  // An access refresh can temporarily unmount the editor. Cache only the author's text.
  const [name, setInputName] = useState(() => cache.getQueryData<string>(draftKey) ?? "");
  const [review, setReview] = useState(() => ({
    id: crypto.randomUUID(), characters: historyMarkTargetIds(targets),
  }));
  const current = historyMarkTargetIds(targets);
  const scopeChanged = !historyMarkScopeMatches(review.characters, current);
  const eligible = canSave && !!csrf && current.length > 0 && current.length <= 100;
  const create = useMutation({
    mutationFn: (request: { id: string; name: string; characters: number[] }) =>
      post<SavedMark>("/api/history/marks", csrf, request),
    onSuccess: () => { void cache.invalidateQueries({ queryKey: ["history-marks"] }); },
  });
  function setName(value: string) {
    setInputName(value);
    if (value) cache.setQueryData(draftKey, value);
    else cache.removeQueries({ queryKey: draftKey, exact: true });
  }
  function reviewCurrent() {
    setReview({ id: crypto.randomUUID(), characters: current });
    create.reset();
    nameField.current?.focus();
  }
  if (create.data) return <div className="actions">
    <MarkLink mark={create.data} />
    <Button variant="outline" disabled={!eligible} onClick={() => {
      setName("");
      reviewCurrent();
    }}>{t("markNow")}</Button>
  </div>;
  return <form className="stack" onSubmit={(event) => {
    event.preventDefault();
    if (scopeChanged || !eligible || create.isPending || !name.trim()) return;
    create.mutate({ ...review, name: name.trim() }, { onSuccess: (mark) => {
      setName("");
      onSaved?.(mark);
    } });
  }}>
    <Dialog.Description className="muted">{t("markHelp")}</Dialog.Description>
    <label className="stack" htmlFor={inputId}>
      {t("markName")}
      <input ref={nameField} id={inputId} name="name" required maxLength={80} autoFocus readOnly={create.isPending}
        value={name} onChange={(event) => setName(event.target.value)} />
    </label>
    {scopeChanged || !eligible ? <div className="stack">
      <p role="status">{t(eligible ? "markScopeChanged" : "markScopeUnavailable")}</p>
      {eligible && <div className="actions">
        <Button type="button" variant="outline" disabled={create.isPending} onClick={reviewCurrent}>
          {t("reviewMarkScope")}
        </Button>
      </div>}
    </div> : <ul className="divided-list history-mark-targets" tabIndex={0} aria-label={t("markTargets")}>
      {targets.map(({ id, name, server }) => <li key={id}>{name} · {server}</li>)}
    </ul>}
    <div className="actions">
      <Button type="submit" disabled={scopeChanged || !eligible || create.isPending || !name.trim()}>
        {t(create.isPending ? "savingMark" : "saveMark")}
      </Button>
      <Button type="button" variant="outline" disabled={create.isPending} onClick={onCancel}>{t("cancel")}</Button>
    </div>
    {create.error && <p role="alert"><RequestErrorText error={create.error} /></p>}
  </form>;
}

export default function MarkButton({ targets, csrf, draft, onView }: {
  targets: readonly MarkTarget[];
  csrf: string;
  draft: string;
  onView?: (id: string) => void;
}) {
  const t = useCopy(historyCopy);
  const locale = useLocale();
  const cache = useQueryClient();
  const draftKey = historyMarkDraftKey(useSession(false).data?.cache_scope, draft);
  const trigger = useRef<HTMLButtonElement>(null);
  const [open, setOpen] = useState(false);
  const [saved, setSaved] = useState<SavedMark | null>(null);
  function close() {
    setOpen(false);
    cache.removeQueries({ queryKey: draftKey, exact: true });
  }
  return <Dialog.Root open={open} onOpenChange={(next) => { if (next) setOpen(true); else close(); }} disablePointerDismissal>
    {targets.length > 0 && <div className="actions" lang={locale}>
      <Dialog.Trigger render={<Button ref={trigger} variant="outline" disabled={targets.length > 100 || !csrf} />}>
        {t("markNow")}
      </Dialog.Trigger>
      {saved && <MarkLink mark={saved} onView={onView} />}
    </div>}
    <Dialog.Portal>
      <Dialog.Backdrop className="pin-backdrop" />
      <Dialog.Popup className="panel pin-dialog stack" lang={locale}
        finalFocus={() => trigger.current?.disabled === false ? trigger.current : document.getElementById("dashboard-content")}>
        <Dialog.Title>{t("markNow")}</Dialog.Title>
        {open && <HistoryMarkEditor targets={targets} csrf={csrf} draftKey={draftKey} onCancel={close}
          onSaved={(mark) => { setSaved(mark); close(); }} />}
      </Dialog.Popup>
    </Dialog.Portal>
  </Dialog.Root>;
}
