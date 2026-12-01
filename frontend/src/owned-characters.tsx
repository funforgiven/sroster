import { useRef, useState } from "react";
import { Dialog } from "@base-ui/react/dialog";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { Button } from "./components/ui/button";
import { accountCopy, deletionWord } from "./lib/account-copy";
import { api, post } from "./lib/api";
import { useCopy, useLocale } from "./lib/locale";
import { useSession } from "./lib/session";
import { RequestErrorText } from "./request-error-text";

type OwnedCharacter = { id: number; name: string; server: string; received_at: number };
type DeleteMode = "delete" | "delete_and_ignore";
type Deletion = { rows: OwnedCharacter[]; mode: DeleteMode };
type DeleteRequest = { characters: number[]; mode: DeleteMode; confirmation: string };
const path = "/api/account/characters";

export function OwnedCharacters() {
  const t = useCopy(accountCopy);
  const locale = useLocale();
  const session = useSession().data;
  const client = useQueryClient();
  const scope = session?.cache_scope;
  const csrf = session?.csrf_token ?? "";
  const summary = useRef<HTMLElement>(null);
  const [selected, setSelected] = useState(new Set<number>());
  const [target, setTarget] = useState<Deletion | null>(null);
  const [confirmation, setConfirmation] = useState("");
  const [deleted, setDeleted] = useState<{ count: number; mode: DeleteMode } | null>(null);
  const key = ["account-characters", scope];
  const list = useQuery({
    queryKey: key,
    queryFn: ({ signal }) => api<OwnedCharacter[]>(path, { signal }),
    enabled: !!scope && !!session?.user,
    meta: { characterAccess: true },
  });
  const remove = useMutation({
    mutationFn: (input: DeleteRequest) => post<void>(`${path}/delete`, csrf, input),
    onSuccess: async (_, { characters: ids, mode }) => {
      const removed = new Set(ids);
      await client.cancelQueries({ queryKey: key });
      client.setQueryData<OwnedCharacter[]>(key, (rows) => rows?.filter(({ id }) => !removed.has(id)));
      setSelected((current) => new Set([...current].filter((id) => !removed.has(id))));
      setTarget(null);
      setConfirmation("");
      setDeleted({ count: ids.length, mode });
      void client.resetQueries({ predicate: (query) => query.meta?.characterAccess === true });
      void client.invalidateQueries({ queryKey: ["party"] });
      void client.invalidateQueries({ queryKey: ["admissions"] });
    },
    onError: () => { void client.invalidateQueries({ queryKey: key }); },
  });
  const rows = list.data ?? [];
  const picked = rows.filter(({ id }) => selected.has(id));
  const allPicked = rows.length > 0 && picked.length === rows.length;
  const disabled = !csrf || !!session?.user?.locked || remove.isPending;
  const ignores = target?.mode === "delete_and_ignore";
  const action = t(ignores ? "deleteAndIgnore" : "delete");
  const targets = target?.rows ?? [];
  const question = targets.length === 1
    ? t(ignores ? "ignoreOne" : "deleteOne")
    : t(ignores ? "ignoreMany" : "deleteMany", { count: targets.length.toLocaleString(locale) });

  function confirm(rows: OwnedCharacter[], mode: DeleteMode) {
    remove.reset();
    setDeleted(null);
    setConfirmation("");
    setTarget({ rows, mode });
  }

  return (
    <section className="panel" aria-label={t("characters")}>
      <details>
        <summary ref={summary}>{t("characters")}{list.data && ` (${rows.length.toLocaleString(locale)})`}</summary>
        <p>{t("ownedHelp")}</p>
        {deleted && <p role="status">
          {t(deleted.mode === "delete_and_ignore" ? "ignoredCount" : "deletedCount", { count: deleted.count.toLocaleString(locale) })}
        </p>}
        {list.isPending && <p role="status">{t("ownedLoading")}</p>}
        {list.error && <p role="alert"><RequestErrorText error={list.error} /></p>}
        {list.data && rows.length === 0 && <p>{t("ownedEmpty")}</p>}
        {rows.length > 0 && (
          <fieldset disabled={disabled} className="stack">
            <legend>{t("forDeletion")}</legend>
            <div className="actions">
              <label>
                <input type="checkbox" checked={allPicked} ref={(input) => {
                  if (input) input.indeterminate = picked.length > 0 && !allPicked;
                }}
                  onChange={() => setSelected(allPicked ? new Set() : new Set(rows.map(({ id }) => id)))} />
                {t("selectAll")}
              </label>
              {picked.length > 0 && <>
                <Button type="button" variant="destructive" onClick={() => confirm(picked, "delete_and_ignore")}>
                  {t("deleteAndIgnore")} ({picked.length.toLocaleString(locale)})
                </Button>
                <Button type="button" variant="outline" onClick={() => confirm(picked, "delete")}>
                  {t("delete")} ({picked.length.toLocaleString(locale)})
                </Button>
              </>}
            </div>
            <ul className="divided-list">
              {rows.map((character) => (
                <li className="row" key={character.id}>
                  <label className="checkbox-option">
                    <input type="checkbox" checked={selected.has(character.id)} onChange={(event) => {
                      const checked = event.currentTarget.checked;
                      setSelected((current) => {
                        const next = new Set(current);
                        if (checked) next.add(character.id);
                        else next.delete(character.id);
                        return next;
                      });
                    }} />
                    {character.server} · {character.name}
                  </label>
                  <div className="actions">
                    <Link to="/characters/$id" params={{ id: String(character.id) }}
                      aria-label={t("openCharacter", { name: character.name, server: character.server })}>{t("open")}</Link>
                    <Button type="button" variant="outline"
                      aria-label={t("deleteCharacter", { name: character.name, server: character.server })}
                      onClick={() => confirm([character], "delete")}>{t("delete")}</Button>
                  </div>
                </li>
              ))}
            </ul>
          </fieldset>
        )}
        <Link to="/installations" hash="new-characters">{t("manageIgnored")}</Link>
      </details>
      <Dialog.Root open={target !== null} onOpenChange={(open) => {
        if (!open && !remove.isPending) setTarget(null);
      }}>
        <Dialog.Portal>
          <Dialog.Backdrop className="pin-backdrop" />
          <Dialog.Popup className="panel pin-dialog" finalFocus={summary}>
            <Dialog.Title>{question}</Dialog.Title>
            <Dialog.Description>
              {t("characterDeletion")} {t(ignores ? "characterIgnore" : "characterRejoin")} {t("characterRetention")}
            </Dialog.Description>
            <ul className="max-h-36 overflow-auto">
              {targets.map(({ id, server, name }) => <li key={id}>{server} · {name}</li>)}
            </ul>
            <form className="stack" onSubmit={(event) => {
              event.preventDefault();
              if (target && !disabled && confirmation === deletionWord) {
                remove.mutate({ characters: targets.map(({ id }) => id), mode: target.mode, confirmation });
              }
            }}>
              <label>
                {t("confirmDelete", { word: deletionWord })}
                <input required value={confirmation} disabled={remove.isPending}
                  autoComplete="off" spellCheck={false}
                  onChange={(event) => setConfirmation(event.currentTarget.value)} />
              </label>
              {remove.error && <p role="alert"><RequestErrorText error={remove.error} /></p>}
              <div className="actions">
                <Dialog.Close render={<Button type="button" variant="outline" disabled={remove.isPending} />}>
                  {t("cancel")}
                </Dialog.Close>
                <Button type="submit" variant="destructive" disabled={disabled || confirmation !== deletionWord}>
                  {remove.isPending ? t("deleting") : action}
                </Button>
              </div>
            </form>
          </Dialog.Popup>
        </Dialog.Portal>
      </Dialog.Root>
    </section>
  );
}
