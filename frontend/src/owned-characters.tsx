import { useRef, useState } from "react";
import { Dialog } from "@base-ui/react/dialog";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { Button } from "./components/ui/button";
import { api, post } from "./lib/api";
import { useSession } from "./lib/session";

type OwnedCharacter = { id: number; name: string; server: string; received_at: number };
const path = "/api/account/characters";

export function OwnedCharacters() {
  const session = useSession().data;
  const client = useQueryClient();
  const scope = session?.cache_scope;
  const csrf = session?.csrf_token ?? "";
  const summary = useRef<HTMLElement>(null);
  const [selected, setSelected] = useState(new Set<number>());
  const [targets, setTargets] = useState<OwnedCharacter[]>([]);
  const [confirmation, setConfirmation] = useState("");
  const [deleted, setDeleted] = useState(0);
  const key = ["account-characters", scope];
  const list = useQuery({
    queryKey: key,
    queryFn: ({ signal }) => api<OwnedCharacter[]>(path, { signal }),
    enabled: !!scope && !!session?.user,
    meta: { characterAccess: true },
  });
  const remove = useMutation({
    mutationFn: (ids: number[]) => post<void>(`${path}/delete`, csrf, { characters: ids, confirmation }),
    onSuccess: async (_, ids) => {
      const removed = new Set(ids);
      await client.cancelQueries({ queryKey: key });
      client.setQueryData<OwnedCharacter[]>(key, (rows) => rows?.filter(({ id }) => !removed.has(id)));
      setSelected((current) => new Set([...current].filter((id) => !removed.has(id))));
      setTargets([]);
      setConfirmation("");
      setDeleted(ids.length);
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

  function confirm(rows: OwnedCharacter[]) {
    remove.reset();
    setDeleted(0);
    setConfirmation("");
    setTargets(rows);
  }

  return (
    <section className="panel" aria-label="Owned characters">
      <details>
        <summary ref={summary}>Characters{list.data && ` (${rows.length})`}</summary>
        <p>Review the characters you own, including those no longer in the recent roster.</p>
        {deleted > 0 && <p role="status">{deleted === 1 ? "Character deleted." : `${deleted} characters deleted.`}</p>}
        {list.isPending && <p role="status">Loading owned characters…</p>}
        {list.error && <p role="alert">{list.error.message}</p>}
        {list.data && rows.length === 0 && <p>No owned characters.</p>}
        {rows.length > 0 && (
          <fieldset disabled={disabled} className="stack">
            <legend>Characters to delete</legend>
            <div className="actions">
              <label>
                <input type="checkbox" checked={allPicked} ref={(input) => {
                  if (input) input.indeterminate = picked.length > 0 && !allPicked;
                }}
                  onChange={() => setSelected(allPicked ? new Set() : new Set(rows.map(({ id }) => id)))} />
                Select all owned characters
              </label>
              <Button variant="destructive" disabled={!picked.length} onClick={() => confirm(picked)}>
                Delete selected{picked.length > 0 && ` (${picked.length})`}
              </Button>
            </div>
            <ul className="stack">
              {rows.map((character) => (
                <li className="row" key={character.id}>
                  <label>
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
                  <Link to="/characters/$id" params={{ id: String(character.id) }}
                    aria-label={`Open ${character.name} on ${character.server}`}>Open</Link>
                  <Button variant="outline" aria-label={`Delete ${character.name} on ${character.server}`}
                    onClick={() => confirm([character])}>Delete</Button>
                </li>
              ))}
            </ul>
          </fieldset>
        )}
        <Link to="/installations" hash="new-characters">Manage ignored characters</Link>
      </details>
      <Dialog.Root open={targets.length > 0} onOpenChange={(open) => {
        if (!open && !remove.isPending) setTargets([]);
      }}>
        <Dialog.Portal>
          <Dialog.Backdrop className="pin-backdrop" />
          <Dialog.Popup className="panel pin-dialog" finalFocus={summary}>
            <Dialog.Title>{targets.length === 1 ? "Delete this character?" : `Delete ${targets.length} characters?`}</Dialog.Title>
            <Dialog.Description>
              This removes the selected characters and their history from Sroster and ends
              their character links and individual grants. They can report again after
              you reconsider them under New characters. Existing account-wide grants apply
              if they rejoin. Earlier backups may keep copies until they expire.
            </Dialog.Description>
            <ul className="max-h-36 overflow-auto">
              {targets.map(({ id, server, name }) => <li key={id}>{server} · {name}</li>)}
            </ul>
            <form className="stack" onSubmit={(event) => {
              event.preventDefault();
              if (!disabled && confirmation === "DELETE") remove.mutate(targets.map(({ id }) => id));
            }}>
              <label>
                Type DELETE to confirm
                <input required value={confirmation} disabled={remove.isPending}
                  autoComplete="off" spellCheck={false}
                  onChange={(event) => setConfirmation(event.currentTarget.value)} />
              </label>
              {remove.error && <p role="alert">{remove.error.message}</p>}
              <div className="actions">
                <Dialog.Close render={<Button type="button" variant="outline" disabled={remove.isPending} />}>
                  Cancel
                </Dialog.Close>
                <Button type="submit" variant="destructive" disabled={disabled || confirmation !== "DELETE"}>
                  {remove.isPending ? "Deleting…" : "Permanently delete"}
                </Button>
              </div>
            </form>
          </Dialog.Popup>
        </Dialog.Portal>
      </Dialog.Root>
    </section>
  );
}
