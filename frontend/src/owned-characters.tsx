import { useRef, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { CharacterRemovalDialog } from "./character-removal-dialog";
import { Button } from "./components/ui/button";
import { accountCopy } from "./lib/account-copy";
import { api, readableQueryData } from "./lib/api";
import { ownedCharactersKey, ownedCharactersPath, type DeleteMode, type OwnedCharacter } from "./lib/character-removal";
import { useCopy, useLocale } from "./lib/locale";
import { useSession } from "./lib/session";
import { RequestErrorText } from "./request-error-text";
import { CharacterListGroups } from "./roster-character-choices";

type Deletion = { rows: OwnedCharacter[]; mode: DeleteMode };

export function OwnedCharacters() {
  const t = useCopy(accountCopy);
  const locale = useLocale();
  const session = useSession().data;
  const scope = session?.cache_scope;
  const csrf = session?.csrf_token ?? "";
  const summary = useRef<HTMLElement>(null);
  const [selected, setSelected] = useState(new Set<number>());
  const [target, setTarget] = useState<Deletion | null>(null);
  const [deleted, setDeleted] = useState<{ count: number; mode: DeleteMode } | null>(null);
  const list = useQuery({
    queryKey: ownedCharactersKey(scope),
    queryFn: ({ signal }) => api<OwnedCharacter[]>(ownedCharactersPath, { signal, cacheScope: scope }),
    enabled: !!scope && !!session?.user,
    meta: { characterAccess: true },
  });
  const data = readableQueryData(list);
  const rows = data ?? [];
  const picked = rows.filter(({ id }) => selected.has(id));
  const allPicked = rows.length > 0 && picked.length === rows.length;
  const disabled = !scope || !csrf || !!session?.user?.locked;

  function confirm(rows: OwnedCharacter[], mode: DeleteMode) {
    setDeleted(null);
    setTarget({ rows, mode });
  }

  return (
    <section className="panel" aria-label={t("characters")}>
      <details>
        <summary ref={summary}>{t("characters")}{data && ` (${rows.length.toLocaleString(locale)})`}</summary>
        <p>{t("ownedHelp")}</p>
        {deleted && <p role="status">
          {t(deleted.mode === "delete_and_ignore" ? "ignoredCount" : "deletedCount", { count: deleted.count.toLocaleString(locale) })}
        </p>}
        {list.isPending && <p role="status">{t("ownedLoading")}</p>}
        {!data && list.error && <p role="alert"><RequestErrorText error={list.error} /></p>}
        {data && rows.length === 0 && <p>{t("ownedEmpty")}</p>}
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
            <CharacterListGroups characters={rows} className="divided-list" render={(character) => (
              <li className="row">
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
            )} />
          </fieldset>
        )}
        <Link to="/installations" hash="new-characters">{t("manageIgnored")}</Link>
      </details>
      <CharacterRemovalDialog selection={target?.rows ?? null} initialMode={target?.mode} finalFocus={summary}
        onDismiss={() => setTarget(null)} onRemoved={(ids, mode) => {
          const removed = new Set(ids);
          setSelected((current) => new Set([...current].filter((id) => !removed.has(id))));
          setTarget(null);
          setDeleted({ count: ids.length, mode });
        }} />
    </section>
  );
}
