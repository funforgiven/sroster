import { AlertDialog } from "@base-ui/react/alert-dialog";
import { Dialog } from "@base-ui/react/dialog";
import { useEffect, useRef, useState, type FormEvent } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { readableQueryData, api, ApiError } from "./lib/api";
import { useCharacterChoices, type CharacterChoice } from "./lib/character-choices";
import { useLiveView } from "./lib/live-views";
import { useCopy, useLocale } from "./lib/locale";
import { notesCopy } from "./lib/notes-copy";
import { noteDetailKey, notePageKey, notesKey } from "./lib/note-queries";
import { currentPageResult, previousPageOffset } from "./lib/offset-pagination";
import { useSession } from "./lib/session";
import { shellCopy } from "./lib/shell-copy";

import { ReminderFields, type Reminder } from "./reminders";
import { RequestErrorText } from "./request-error-text";
import { GroupedCharacterChoices, GroupedCharacterSelect } from "./roster-character-choices";

type Todo = { id: string; text: string; done: boolean };
type Note = {
  id: string;
  revision: number;
  title: string;
  body: string;
  done: boolean;
  todos: Todo[];
  characters: CharacterChoice[];
  updated: number;
  reminders: Reminder[];
};
type Draft = Omit<Note, "characters" | "updated"> & { characters: number[] };
type NotePage = { notes: Note[]; next_offset: number | null; previous_offset?: number };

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

async function readNote(id: string, scope: string, signal: AbortSignal) {
  try {
    return { note: await api<Note>("/api/notes/" + id, { signal, cacheScope: scope }) };
  } catch (error) {
    if (error instanceof ApiError && error.status === 404) return { note: null };
    throw error;
  }
}

export function Notes({ csrf }: { csrf: string }) {
  const t = useCopy(notesCopy);
  const shell = useCopy(shellCopy);
  const locale = useLocale();
  const queries = useQueryClient();
  const scope = useSession(false).data?.cache_scope ?? null;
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
  const targets = useCharacterChoices();
  const choices = readableQueryData(targets);
  const characterRevoked = !!choices && character !== "" && character !== "none"
    && !choices.characters.some((c) => String(c.id) === character);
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
  const listKey = notePageKey(scope, params.toString());
  const live = useLiveView({ topic: "note_list", filter: {
    q: search, done: status === "" ? null : status === "true", character: activeCharacter || null, offset: activeOffset,
  } }, listKey, scope !== null);
  const list = useQuery({
    meta: { characterAccess: true },
    queryKey: listKey,
    enabled: scope !== null,
    queryFn: ({ signal }) =>
      api<NotePage>("/api/notes?" + params, { signal, cacheScope: scope }),
    staleTime: 0,
    refetchInterval: live ? false : 15000,
    refetchOnWindowFocus: !live,
  });
  const page = currentPageResult(list, live);
  const previousOffset = previousPageOffset(activeOffset, undefined, page?.previous_offset);
  const recovering = previousOffset !== null && page?.notes.length === 0 && !list.isError;
  useEffect(() => {
    if (recovering && previousOffset !== null && !list.isFetching) {
      setOffset((current) => current === activeOffset ? previousOffset : current);
    }
  }, [activeOffset, list.isFetching, previousOffset, recovering]);

  function openNote(note: Note, trigger: HTMLElement | null) {
    origin.current = trigger;
    setDraft(editable(note));
    setEditorOpen(true);
  }

  async function refreshNotes() {
    await Promise.all([
      queries.invalidateQueries({ queryKey: notesKey(scope) }),
      queries.invalidateQueries({ queryKey: ["notifications", scope], exact: true }),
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
        const saved = await api<Note>("/api/notes/" + id, { cacheScope: scope });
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
    onSettled: () => queries.invalidateQueries({ queryKey: notesKey(scope) }),
    onSuccess: (note) => {
      if (status && String(note.done) !== status) {
        composer.current?.focus();
      }
    },
  });
  function submitNote(event: FormEvent) {
    event.preventDefault();
    const text = title.trim();
    if (!text || !csrf || scope === null || create.isPending) return;
    creatingId.current ??= crypto.randomUUID();
    create.mutate({ id: creatingId.current, title: text });
  }
  function find(event: FormEvent) {
    event.preventDefault();
    setOffset(0);
    setSearch(q.trim());
  }

  const statusFilters = [
    ["", t("all")], ["false", t("open")], ["true", t("done")],
  ] as const;
  const filtered = !!search || activeCharacter !== "" || status !== "false";
  return (
    <div className="notes-page">
      <div className="page-header">
        <div>
          <h1>{shell("notes")}</h1>
          <p>{t("introduction")}</p>
        </div>
      </div>
      <div className="stack">
        <form className="notes-composer" onSubmit={submitNote}>
          <input
            ref={composer}
            aria-label={t("newTitle")}
            placeholder={t("addNote")}
            maxLength={200}
            value={title}
            readOnly={create.isPending}
            onChange={(event) => {
              if (event.target.value.trim() !== title.trim()) creatingId.current = null;
              setTitle(event.target.value);
            }}
          />
          <Button type="submit" disabled={!title.trim() || !csrf || scope === null || create.isPending}>
            {t(create.isPending ? "adding" : "add")}
          </Button>
        </form>
        {create.error && <p role="alert"><RequestErrorText error={create.error} /></p>}
        <form className="filter-bar notes-filters" onSubmit={find}>
          <div className="filter-search">
            <input type="search" aria-label={t("searchNotes")} placeholder={t("searchNotes")}
              value={q} maxLength={200} onChange={(event) => setQ(event.target.value)} />
          </div>
          <Button type="submit" variant="outline">{t("search")}</Button>
          <GroupedCharacterSelect characters={choices?.characters} aria-label={t("characterFilter")} value={activeCharacter} onChange={(event) => {
            setCharacter(event.target.value);
            setOffset(0);
          }}>
            <option value="">{t("everyCharacter")}</option>
            <option value="none">{t("noCharacter")}</option>
          </GroupedCharacterSelect>
          <div className="segmented" role="group" aria-label={t("statusFilter")}>
            {statusFilters.map(([value, label]) => (
              <Button
                key={value}
                type="button"
                variant="ghost"
                aria-pressed={status === value}
                onClick={() => {
                  setStatus(value);
                  setOffset(0);
                }}
              >{label}</Button>
            ))}
          </div>
        </form>
        {!choices && targets.error && <p role="alert"><RequestErrorText error={targets.error} /></p>}
      </div>
      {complete.error && <p role="alert"><RequestErrorText error={complete.error} /></p>}
      {!page && list.isError ? (
        <p role="alert"><RequestErrorText error={list.error} /></p>
      ) : !page || recovering ? (
        <p role="status">{t("loading")}</p>
      ) : page.notes.length ? (
        <ul className="card-grid">
          {page.notes.map((note) => {
            const doneTasks = note.todos.filter((task) => task.done).length;
            return (
              <li className="panel note-card" key={note.id}>
                <div className="row">
                  <h2>
                    <button className="item-name" onClick={(event) => openNote(note, event.currentTarget)}>
                      {note.title}
                    </button>
                  </h2>
                  {note.done && <span className="badge" data-tone="ok">{t("doneStatus")}</span>}
                </div>
                {note.body && <p className="note-card-body">{note.body}</p>}
                {note.todos.length > 0 && (
                  <ul className="note-card-tasks">
                    {note.todos.slice(0, 4).map((task) => (
                      <li key={task.id} data-done={task.done || undefined}>
                        <span aria-hidden="true">{task.done ? "✓" : "○"}</span>
                        <span aria-hidden="true">{task.text}</span>
                        <span className="sr-only">
                          {t(task.done ? "completedTaskText" : "openTaskText", { task: task.text })}
                        </span>
                      </li>
                    ))}
                  </ul>
                )}
                {(note.todos.length > 0 || note.characters.length > 0) && (
                  <div className="note-card-meta">
                    {note.todos.length > 0 && (
                      <span className="badge">
                        {t("checklistProgress", {
                          completed: doneTasks.toLocaleString(locale),
                          total: note.todos.length.toLocaleString(locale),
                        })}
                      </span>
                    )}
                    {note.characters.map((c) => (
                      <span className="badge" key={c.id}>{c.name}</span>
                    ))}
                  </div>
                )}
                <div className="note-card-footer">
                  <Button
                    size="sm"
                    variant="outline"
                    disabled={complete.isPending}
                    aria-label={t(note.done ? "reopenNamed" : "completeNamed", { name: note.title })}
                    onClick={() => complete.mutate(note)}
                  >{t(note.done ? "reopen" : "markDone")}</Button>
                  <Button
                    size="sm"
                    variant="ghost"
                    aria-label={t("editNamed", { name: note.title })}
                    onClick={(event) => openNote(note, event.currentTarget)}
                  >{t("edit")}</Button>
                </div>
              </li>
            );
          })}
        </ul>
      ) : (
        <p role="status">{t(filtered ? "noMatching" : "noOpen")}</p>
      )}
      {(previousOffset !== null || page?.next_offset != null) && (
        <nav className="actions" aria-label={t("pages")}>
          <Button variant="outline" disabled={previousOffset === null}
            onClick={() => { if (previousOffset !== null) setOffset(previousOffset); }}>{t("previous")}</Button>
          <Button variant="outline" disabled={page?.next_offset == null}
            onClick={() => {
              if (page?.next_offset != null) setOffset(page.next_offset);
            }}>{t("next")}</Button>
        </nav>
      )}
      {draft && scope !== null && (
        <Editor
          key={draft.id}
          initial={draft}
          open={editorOpen}
          csrf={csrf}
          scope={scope}
          roster={choices?.characters ?? []}
          accessReady={!!choices && !targets.error}
          accessError={targets.error?.message}
          returnFocus={() => origin.current?.isConnected ? origin.current : composer.current}
          onClose={closeEditor}
          onClosed={() => setDraft(null)}
          onFinish={(note) => {
            if (!note || (status && String(note.done) !== status)) {
              origin.current = composer.current;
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
  scope,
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
  scope: string;
  roster: CharacterChoice[];
  accessReady: boolean;
  accessError?: string;
  returnFocus: () => HTMLElement | null;
  onClose: () => void;
  onClosed: () => void;
  onFinish: (note: Note | null) => Promise<void>;
}) {
  const t = useCopy(notesCopy);
  const [draft, setDraft] = useState(initial);
  const [task, setTask] = useState("");
  const [deleteTitle, setDeleteTitle] = useState<string | null>(null);
  const confirmDelete = deleteTitle !== null;
  const titleField = useRef<HTMLInputElement>(null);
  const keepNote = useRef<HTMLButtonElement>(null);
  const url = "/api/notes/" + initial.id;
  const queries = useQueryClient();
  const noteKey = noteDetailKey(scope, initial.id);
  const live = useLiveView({ topic: "note_detail", note: initial.id }, noteKey, open);
  const latest = useQuery({
    queryKey: noteKey,
    meta: { characterAccess: true },
    enabled: open,
    queryFn: ({ signal }) => readNote(initial.id, scope, signal),
    refetchOnMount: "always",
    refetchInterval: live ? false : 15000,
    refetchOnWindowFocus: !live,
  });
  const stored = live || latest.isFetchedAfterMount ? readableQueryData(latest)?.note : undefined;
  const newer = stored != null && stored.revision !== draft.revision ? stored : null;
  const writable = !!csrf && stored?.revision === draft.revision && !latest.isError;
  const visibleIds = new Set(roster.map((c) => c.id));
  const characters = draft.characters.filter((id) => visibleIds.has(id));
  const storedReminders = stored && stored.revision === draft.revision
    ? new Map(stored.reminders.map((reminder) => [reminder.id, reminder])) : null;
  const reminders = draft.reminders.filter(
    (r) => r.character === null || characters.includes(r.character),
  ).map((reminder) => storedReminders?.get(reminder.id) ?? reminder);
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
      setDeleteTitle(null);
      return onFinish(note);
    },
    onError: (error) => {
      if (error instanceof ApiError && (error.status === 404 || error.status === 409)) {
        void queries.invalidateQueries({ queryKey: noteKey });
      }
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
            <Dialog.Title>{t("editNote")}</Dialog.Title>
            <Dialog.Close render={<Button variant="outline" disabled={mutate.isPending} />}>{t("close")}</Dialog.Close>
          </header>
          <Dialog.Description className="muted">{t("editorHelp")}</Dialog.Description>
          <form
            className="stack note-editor"
            onSubmit={(e) => {
              e.preventDefault();
              if (writable && accessReady && !mutate.isPending && draft.title.trim()) mutate.mutate(false);
            }}
          >
            <label>
              {t("title")}
              <input
                ref={titleField}
                required
                maxLength={200}
                value={draft.title}
                onChange={(e) => setDraft({ ...draft, title: e.target.value })}
              />
            </label>
            <label>
              {t("text")}
              <textarea
                rows={5}
                maxLength={Math.max(5000, initial.body.length)}
                value={draft.body}
                onChange={(e) => setDraft({ ...draft, body: e.target.value })}
              />
            </label>
            <fieldset>
              <legend>{t("tasks")}</legend>
              {draft.todos.map((row) => (
                <div className="note-task" key={row.id}>
                  <input
                    type="checkbox"
                    aria-label={t("completeTask", { name: row.text })}
                    checked={row.done}
                    onChange={(e) =>
                      setDraft({
                        ...draft,
                        todos: draft.todos.map((task) =>
                          task.id === row.id
                            ? { ...task, done: e.target.checked }
                            : task,
                        ),
                      })
                    }
                  />
                  <input
                    aria-label={t("todo")}
                    required
                    maxLength={300}
                    value={row.text}
                    onChange={(event) => setDraft({
                      ...draft,
                      todos: draft.todos.map((todo) => todo.id === row.id
                        ? { ...todo, text: event.target.value }
                        : todo),
                    })}
                  />
                  <Button
                    type="button"
                    variant="outline"
                    aria-label={t("removeTask", { name: row.text })}
                    onClick={() =>
                      setDraft({
                        ...draft,
                        todos: draft.todos.filter((task) => task.id !== row.id),
                      })
                    }
                  >
                    {t("remove")}
                  </Button>
                </div>
              ))}
              <div className="actions">
                <label>
                  {t("addTodo")}{" "}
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
                  {t("addTask")}
                </Button>
              </div>
            </fieldset>
            <fieldset>
              <legend>{t("linked")}</legend>
              <GroupedCharacterChoices characters={roster} render={(c) => (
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
              )} />
            </fieldset>
            <ReminderFields
              key={draft.revision}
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
              {t("doneStatus")}
            </label>
            {accessError && <p role="alert"><RequestErrorText error={accessError} /></p>}
            {!stored && latest.error && <p role="alert"><RequestErrorText error={latest.error} /></p>}
            {stored === null && <p role="status">{t("noteUnavailableDraft")}</p>}
            {newer && <div className="stack">
              <p role="status">{t("noteChangedDraft")}</p>
              <div className="actions"><Button type="button" variant="outline" disabled={mutate.isPending} onClick={() => {
                setDraft(editable(newer));
                setTask("");
                mutate.reset();
                titleField.current?.focus();
              }}>{t("discardAndLoad")}</Button></div>
            </div>}
            {mutate.error && !confirmDelete && <p role="alert"><RequestErrorText error={mutate.error} /></p>}
            <div className="actions">
              <AlertDialog.Root
                open={confirmDelete}
                onOpenChange={(next) => {
                  if (mutate.isPending) return;
                  if (!next) mutate.reset();
                  setDeleteTitle(next && writable ? stored?.title ?? null : null);
                }}
              >
                <AlertDialog.Trigger render={<Button type="button" variant="outline" disabled={!writable || mutate.isPending} />}>
                  {t("delete")}
                </AlertDialog.Trigger>
                <AlertDialog.Portal>
                  <AlertDialog.Backdrop className="pin-backdrop note-delete-backdrop" />
                  <AlertDialog.Popup className="panel pin-dialog note-delete-dialog" initialFocus={keepNote}>
                    <AlertDialog.Title>{t("deleteNamed", { name: deleteTitle ?? initial.title })}</AlertDialog.Title>
                    <AlertDialog.Description>{t("deleteHelp")}</AlertDialog.Description>
                    {!writable && <p role="status">{t(stored === null ? "noteUnavailableDraft" : "deleteReviewExpired")}</p>}
                    {mutate.error && <p role="alert"><RequestErrorText error={mutate.error} /></p>}
                    <div className="actions">
                      <AlertDialog.Close render={<Button ref={keepNote} type="button" variant="outline" disabled={mutate.isPending} />}>
                        {t("cancel")}
                      </AlertDialog.Close>
                      <Button type="button" variant="destructive" disabled={!writable || mutate.isPending}
                        onClick={() => { if (writable && !mutate.isPending) mutate.mutate(true); }}>
                        {t("delete")}
                      </Button>
                    </div>
                  </AlertDialog.Popup>
                </AlertDialog.Portal>
              </AlertDialog.Root>
              <Dialog.Close render={<Button variant="outline" type="button" disabled={mutate.isPending} />}>
                {t("cancel")}
              </Dialog.Close>
              <Button
                disabled={!writable || !accessReady || mutate.isPending || !draft.title.trim()}
                type="submit"
              >
                {t("save")}
              </Button>
            </div>
          </form>
        </Dialog.Popup>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
