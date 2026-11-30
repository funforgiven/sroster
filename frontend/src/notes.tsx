import { AlertDialog } from "@base-ui/react/alert-dialog";
import { Dialog } from "@base-ui/react/dialog";
import { useEffect, useRef, useState, type FormEvent } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { PageTour } from "./guided-tours";
import { api, ApiError } from "./lib/api";

import { ReminderFields, type Reminder } from "./reminders";

type Todo = { id: string; text: string; done: boolean };
type CharacterLink = { id: number; name: string; server: string };
type Note = {
  id: string;
  revision: number;
  title: string;
  body: string;
  done: boolean;
  todos: Todo[];
  characters: CharacterLink[];
  updated: number;
  reminders: Reminder[];
};
type Draft = Omit<Note, "characters" | "updated"> & { characters: number[] };

function editable(n: Note): Draft {
  return {
    id: n.id,
    revision: n.revision,
    title: n.title,
    body: n.body,
    done: n.done,
    todos: n.todos,
    reminders: n.reminders,
    characters: n.characters.map((c) => c.id),
  };
}

function writeNote(id: string, csrf: string, method: "PUT" | "PATCH", payload: object) {
  return api<Note>("/api/notes/" + id, {
    method,
    headers: { "Content-Type": "application/json", "X-CSRF-Token": csrf },
    body: JSON.stringify(payload),
  });
}

export function Notes({ csrf }: { csrf: string }) {
  const queries = useQueryClient();
  const composer = useRef<HTMLInputElement>(null);
  const origin = useRef<HTMLElement | null>(null);
  const creatingId = useRef<string | null>(null);
  const [title, setTitle] = useState("");
  const [q, setQ] = useState("");
  const [status, setStatus] = useState("false");
  const [character, setCharacter] = useState("");
  const [offset, setOffset] = useState(0);
  const [draft, setDraft] = useState<Draft | null>(null);
  const [editorOpen, setEditorOpen] = useState(false);
  const [search, setSearch] = useState("");
  const targets = useQuery({
    queryKey: ["note-characters"],
    meta: { characterAccess: true },
    queryFn: ({ signal }) =>
      api<{ characters: CharacterLink[] }>("/api/notes/characters", { signal }),
  });
  const characterRevoked = !!targets.data && character !== "" && character !== "none"
    && !targets.data.characters.some((c) => String(c.id) === character);
  const activeCharacter = characterRevoked ? "" : character;
  const activeOffset = characterRevoked ? 0 : offset;
  useEffect(() => {
    if (characterRevoked) {
      setCharacter("");
      setOffset(0);
    }
  }, [characterRevoked]);
  const params = new URLSearchParams({ q: search, offset: String(activeOffset) });
  if (status) params.set("done", status);
  if (activeCharacter) params.set("character", activeCharacter);
  const list = useQuery({
    meta: { characterAccess: true },
    queryKey: ["notes", search, status, activeCharacter, activeOffset],
    queryFn: ({ signal }) =>
      api<{ notes: Note[]; next_offset: number | null }>("/api/notes?" + params, { signal }),
  });

  function openNote(note: Note, trigger: HTMLElement | null) {
    origin.current = trigger;
    setDraft(editable(note));
    setEditorOpen(true);
  }

  async function refreshNotes() {
    await Promise.all([
      queries.invalidateQueries({ queryKey: ["notes"] }),
      queries.invalidateQueries({ queryKey: ["notifications"] }),
    ]);
  }
  function closeEditor() {
    setEditorOpen(false);
    return refreshNotes();
  }

  const create = useMutation({
    mutationFn: async ({ id, title }: { id: string; title: string }) => {
      try {
        return await writeNote(id, csrf, "PUT", { revision: 0, title });
      } catch (error) {
        if (!(error instanceof ApiError) || error.status !== 409) throw error;
        // The previous create may have succeeded before its response was lost.
        const saved = await api<Note>("/api/notes/" + id);
        if (saved.title !== title) throw error;
        return saved;
      }
    },
    onSuccess: async (note) => {
      creatingId.current = null;
      setTitle("");
      setOffset(0);
      openNote(note, composer.current);
      await refreshNotes();
    },
  });
  const complete = useMutation({
    mutationFn: (note: Note) => writeNote(note.id, csrf, "PATCH", {
      revision: note.revision,
      done: !note.done,
    }),
    onSettled: () => queries.invalidateQueries({ queryKey: ["notes"] }),
    onSuccess: (note) => {
      if (status && String(note.done) !== status) {
        if (offset > 0 && list.data?.notes.length === 1) setOffset(Math.max(0, offset - 50));
        composer.current?.focus();
      }
    },
  });
  function submitNote(event: FormEvent) {
    event.preventDefault();
    const text = title.trim();
    if (!text || create.isPending) return;
    creatingId.current ??= crypto.randomUUID();
    create.mutate({ id: creatingId.current, title: text });
  }
  function find(event: FormEvent) {
    event.preventDefault();
    setOffset(0);
    setSearch(q.trim());
  }

  const statusFilters = [
    ["", "All"], ["false", "Open"], ["true", "Done"],
  ] as const;
  const filtered = !!search || activeCharacter !== "" || status !== "false";
  return (
    <div className="notes-page">
      <header>
        <h1>Notes</h1>
        <p>To-dos and reminders for your characters.</p>
      </header>
      <PageTour tour="notes" />
      <section className="panel stack">
        <form className="notes-composer" onSubmit={submitNote}>
          <input
            ref={composer}
            aria-label="New note title"
            placeholder="Add a note…"
            maxLength={200}
            value={title}
            readOnly={create.isPending}
            onChange={(event) => {
              if (event.target.value.trim() !== title.trim()) creatingId.current = null;
              setTitle(event.target.value);
            }}
          />
          <Button type="submit" disabled={!title.trim() || create.isPending}>
            {create.isPending ? "Adding…" : "Add"}
          </Button>
        </form>
        {create.error && <p role="alert">{create.error.message}</p>}
        <form className="actions notes-filters" onSubmit={find}>
          <label>
            Search notes
            <input type="search" value={q} maxLength={200} onChange={(event) => setQ(event.target.value)} />
          </label>
          <Button type="submit" variant="outline">Search</Button>
          <label>
            Filter by character
            <select value={activeCharacter} onChange={(event) => {
              setCharacter(event.target.value);
              setOffset(0);
            }}>
              <option value="">Every character</option>
              <option value="none">No character</option>
              {targets.data?.characters.map((c) => (
                <option key={c.id} value={c.id}>{c.server} · {c.name}</option>
              ))}
            </select>
          </label>
          <div className="actions" role="group" aria-label="Filter by status">
            {statusFilters.map(([value, label]) => (
              <Button
                key={value}
                type="button"
                variant={status === value ? "default" : "outline"}
                aria-pressed={status === value}
                onClick={() => {
                  setStatus(value);
                  setOffset(0);
                }}
              >{label}</Button>
            ))}
          </div>
        </form>
        {targets.error && <p role="alert">{targets.error.message}</p>}
      </section>
      {complete.error && <p role="alert">{complete.error.message}</p>}
      {list.isError ? (
        <p role="alert">{list.error.message}</p>
      ) : list.isPending ? (
        <p role="status">Loading notes…</p>
      ) : list.data.notes.length ? (
        <ul className="notes-list">
          {list.data.notes.map((note) => (
            <li className="panel notes-list-row" key={note.id}>
              <div>
                <h2>
                  <button className="item-name" onClick={(event) => openNote(note, event.currentTarget)}>
                    {note.title}
                  </button>
                </h2>
                <p>
                  {note.done ? "Done" : "Open"}
                  {note.todos.length > 0 && (
                    <> · {note.todos.filter((task) => task.done).length}/{note.todos.length} tasks</>
                  )}
                </p>
                {note.characters.length > 0 && (
                  <small>{note.characters.map((c) => c.server + " · " + c.name).join(", ")}</small>
                )}
              </div>
              <div className="actions">
                <Button
                  variant="outline"
                  disabled={complete.isPending}
                  aria-label={(note.done ? "Reopen " : "Mark done ") + note.title}
                  onClick={() => complete.mutate(note)}
                >{note.done ? "Reopen" : "Done"}</Button>
                <Button
                  variant="outline"
                  aria-label={"Edit " + note.title}
                  onClick={(event) => openNote(note, event.currentTarget)}
                >Edit</Button>
              </div>
            </li>
          ))}
        </ul>
      ) : (
        <p>{filtered || activeOffset ? "No matching notes." : "No open notes."}</p>
      )}
      {(activeOffset > 0 || list.data?.next_offset != null) && (
        <nav className="actions" aria-label="Note pages">
          <Button variant="outline" disabled={!activeOffset}
            onClick={() => setOffset(Math.max(0, activeOffset - 50))}>Previous</Button>
          <Button variant="outline" disabled={list.data?.next_offset == null}
            onClick={() => {
              if (list.data?.next_offset != null) setOffset(list.data.next_offset);
            }}>Next</Button>
        </nav>
      )}
      {draft && (
        <Editor
          key={draft.id}
          initial={draft}
          open={editorOpen}
          csrf={csrf}
          roster={targets.data?.characters ?? []}
          accessReady={!!targets.data && !targets.error}
          accessError={targets.error?.message}
          returnFocus={() => origin.current?.isConnected ? origin.current : composer.current}
          onClose={closeEditor}
          onClosed={() => setDraft(null)}
          onFinish={(note) => {
            if (!note || (status && String(note.done) !== status)) {
              origin.current = composer.current;
              if (offset > 0 && list.data?.notes.length === 1) setOffset(Math.max(0, offset - 50));
            }
            return closeEditor();
          }}
        />
      )}
    </div>
  );
}

function Editor({
  initial,
  open,
  csrf,
  roster,
  accessReady,
  accessError,
  returnFocus,
  onClose,
  onClosed,
  onFinish,
}: {
  initial: Draft;
  open: boolean;
  csrf: string;
  roster: CharacterLink[];
  accessReady: boolean;
  accessError?: string;
  returnFocus: () => HTMLElement | null;
  onClose: () => void;
  onClosed: () => void;
  onFinish: (note: Note | null) => Promise<void>;
}) {
  const [draft, setDraft] = useState(initial);
  const [task, setTask] = useState("");
  const [confirmDelete, setConfirmDelete] = useState(false);
  const titleField = useRef<HTMLInputElement>(null);
  const keepNote = useRef<HTMLButtonElement>(null);
  const url = "/api/notes/" + initial.id;
  const visibleIds = new Set(roster.map((c) => c.id));
  const characters = draft.characters.filter((id) => visibleIds.has(id));
  const reminders = draft.reminders.filter(
    (r) => r.character === null || characters.includes(r.character),
  );
  const mutate = useMutation({
    mutationFn: async (remove: boolean) => {
      if (remove) {
        await api<void>(url + "?revision=" + draft.revision, {
          method: "DELETE",
          headers: { "X-CSRF-Token": csrf },
        });
        return null;
      }
      return writeNote(draft.id, csrf, "PUT", { ...draft, characters, reminders });
    },
    onSuccess: (note) => {
      setConfirmDelete(false);
      return onFinish(note);
    },
  });
  function addTask() {
    const text = task.trim();
    if (!text || draft.todos.length >= 100) return;
    setDraft({
      ...draft,
      todos: [...draft.todos, { id: crypto.randomUUID(), text, done: false }],
    });
    setTask("");
  }
  return (
    <Dialog.Root
      open={open}
      disablePointerDismissal
      onOpenChange={(next) => { if (!next && !mutate.isPending && !confirmDelete) onClose(); }}
      onOpenChangeComplete={(next) => { if (!next) onClosed(); }}
    >
      <Dialog.Portal>
        <Dialog.Backdrop className="pin-backdrop" />
        <Dialog.Popup className="panel pin-dialog notes-dialog" initialFocus={titleField} finalFocus={returnFocus}>
          <header className="row">
            <Dialog.Title>Edit note</Dialog.Title>
            <Dialog.Close render={<Button variant="outline" disabled={mutate.isPending} />}>Close</Dialog.Close>
          </header>
          <Dialog.Description className="muted">Keep a checklist, link characters, and set reminders.</Dialog.Description>
          <form
            className="stack note-editor"
            onSubmit={(e) => {
              e.preventDefault();
              if (accessReady && !mutate.isPending && draft.title.trim()) mutate.mutate(false);
            }}
          >
            <label>
              Title
              <input
                ref={titleField}
                required
                maxLength={200}
                value={draft.title}
                onChange={(e) => setDraft({ ...draft, title: e.target.value })}
              />
            </label>
            <label>
              Text
              <textarea
                rows={5}
                maxLength={Math.max(5000, initial.body.length)}
                value={draft.body}
                onChange={(e) => setDraft({ ...draft, body: e.target.value })}
              />
            </label>
            <fieldset>
              <legend>To-dos</legend>
              {draft.todos.map((t) => (
                <div className="note-task" key={t.id}>
                  <input
                    type="checkbox"
                    aria-label={"Complete " + t.text}
                    checked={t.done}
                    onChange={(e) =>
                      setDraft({
                        ...draft,
                        todos: draft.todos.map((task) =>
                          task.id === t.id
                            ? { ...task, done: e.target.checked }
                            : task,
                        ),
                      })
                    }
                  />
                  <input
                    aria-label="To-do"
                    required
                    maxLength={300}
                    value={t.text}
                    onChange={(event) => setDraft({
                      ...draft,
                      todos: draft.todos.map((todo) => todo.id === t.id
                        ? { ...todo, text: event.target.value }
                        : todo),
                    })}
                  />
                  <Button
                    type="button"
                    variant="outline"
                    aria-label={"Remove " + t.text}
                    onClick={() =>
                      setDraft({
                        ...draft,
                        todos: draft.todos.filter((task) => task.id !== t.id),
                      })
                    }
                  >
                    Remove
                  </Button>
                </div>
              ))}
              <div className="actions">
                <label>
                  Add a to-do{" "}
                  <input
                    value={task}
                    maxLength={300}
                    onChange={(e) => setTask(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") {
                        e.preventDefault();
                        addTask();
                      }
                    }}
                  />
                </label>
                <Button
                  type="button"
                  variant="outline"
                  disabled={!task.trim() || draft.todos.length >= 100}
                  onClick={addTask}
                >
                  Add task
                </Button>
              </div>
            </fieldset>
            <fieldset>
              <legend>Linked characters</legend>
              {roster.map((c) => (
                <label key={c.id}>
                  <input
                    type="checkbox"
                    checked={draft.characters.includes(c.id)}
                    onChange={(e) =>
                      setDraft({
                        ...draft,
                        characters: e.target.checked
                          ? [...draft.characters, c.id]
                          : draft.characters.filter((id) => id !== c.id),
                      })
                    }
                  />{" "}
                  {c.server} · {c.name}
                </label>
              ))}
            </fieldset>
            <ReminderFields
              value={reminders}
              onChange={(reminders) => setDraft({ ...draft, reminders })}
              characters={roster.filter((c) => draft.characters.includes(c.id))}
            />
            <label>
              <input
                type="checkbox"
                role="switch"
                checked={draft.done}
                onChange={(e) => setDraft({ ...draft, done: e.target.checked })}
              />{" "}
              Done
            </label>
            {accessError && <p role="alert">{accessError}</p>}
            {mutate.error && !confirmDelete && <p role="alert">{mutate.error.message}</p>}
            <div className="actions">
              <AlertDialog.Root
                open={confirmDelete}
                onOpenChange={(next) => {
                  if (mutate.isPending) return;
                  if (!next) mutate.reset();
                  setConfirmDelete(next);
                }}
              >
                <AlertDialog.Trigger render={<Button type="button" variant="outline" disabled={mutate.isPending} />}>
                  Delete note
                </AlertDialog.Trigger>
                <AlertDialog.Portal>
                  <AlertDialog.Backdrop className="pin-backdrop note-delete-backdrop" />
                  <AlertDialog.Popup className="panel pin-dialog note-delete-dialog" initialFocus={keepNote}>
                    <AlertDialog.Title>Delete “{initial.title}”?</AlertDialog.Title>
                    <AlertDialog.Description>This also deletes the note’s checklist and reminders.</AlertDialog.Description>
                    {mutate.error && <p role="alert">{mutate.error.message}</p>}
                    <div className="actions">
                      <AlertDialog.Close render={<Button ref={keepNote} type="button" variant="outline" disabled={mutate.isPending} />}>
                        Cancel
                      </AlertDialog.Close>
                      <Button type="button" variant="destructive" disabled={mutate.isPending} onClick={() => mutate.mutate(true)}>
                        Delete note
                      </Button>
                    </div>
                  </AlertDialog.Popup>
                </AlertDialog.Portal>
              </AlertDialog.Root>
              <Dialog.Close render={<Button variant="outline" type="button" disabled={mutate.isPending} />}>
                Cancel
              </Dialog.Close>
              <Button
                disabled={!accessReady || mutate.isPending || !draft.title.trim()}
                type="submit"
              >
                Save note
              </Button>
            </div>
          </form>
        </Dialog.Popup>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
