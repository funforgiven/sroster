import { useState, type FormEvent } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { PageTour } from "./guided-tours";
import { api } from "./lib/api";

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

export function Notes({ csrf }: { csrf: string }) {
  const queries = useQueryClient();
  const [q, setQ] = useState("");
  const [status, setStatus] = useState("");
  const [character, setCharacter] = useState("");
  const [offset, setOffset] = useState(0);
  const [draft, setDraft] = useState<Draft | null>(null);
  const [search, setSearch] = useState("");
  const params = new URLSearchParams({ q: search, offset: String(offset) });
  if (status) params.set("done", status);
  if (character) params.set("character", character);
  const list = useQuery({
    meta: { characterAccess: true },
    queryKey: ["notes", search, status, character, offset],
    queryFn: () =>
      api<{ notes: Note[]; next_offset: number | null }>(
        "/api/notes?" + params,
      ),
  });
  const targets = useQuery({
    queryKey: ["note-characters"],
    meta: { characterAccess: true },
    queryFn: () =>
      api<{ characters: CharacterLink[] }>("/api/notes/characters"),
  });
  function makeNote() {
    setDraft({
      id: crypto.randomUUID(),
      revision: 0,
      title: "",
      body: "",
      done: false,
      todos: [],
      reminders: [],
      characters: [],
    });
  }
  async function finish() {
    setDraft(null);
    await Promise.all([
      queries.invalidateQueries({ queryKey: ["notes"] }),
      queries.invalidateQueries({ queryKey: ["notifications"] }),
    ]);
  }
  function find(e: FormEvent) {
    e.preventDefault();
    setOffset(0);
    setSearch(q.trim());
  }
  if (draft) {
    return (
      <Editor
        key={draft.id}
        initial={draft}
        csrf={csrf}
        roster={targets.data?.characters ?? []}
        accessReady={!!targets.data && !targets.error}
        accessError={targets.error?.message}
        onClose={finish}
        onFinish={finish}
      />
    );
  }
  return (
    <>
      <div className="row">
        <h1>Notes</h1>
        <Button onClick={makeNote}>New note</Button>
      </div>
      <PageTour tour="notes" />
      <form className="panel actions" onSubmit={find}>
        <label>
          Search notes{" "}
          <input
            type="search"
            value={q}
            maxLength={200}
            onChange={(e) => setQ(e.target.value)}
          />
        </label>
        <label>
          Status{" "}
          <select
            value={status}
            onChange={(e) => {
              setStatus(e.target.value);
              setOffset(0);
            }}
          >
            <option value="">All</option>
            <option value="false">Open</option>
            <option value="true">Done</option>
          </select>
        </label>
        <label>
          Character{" "}
          <select
            value={character}
            onChange={(e) => {
              setCharacter(e.target.value);
              setOffset(0);
            }}
          >
            <option value="">All characters</option>
            {targets.data?.characters.map((c) => (
              <option key={c.id} value={c.id}>
                {c.server} · {c.name}
              </option>
            ))}
          </select>
        </label>
        <Button type="submit">Search</Button>
      </form>
      {list.isError ? (
        <p role="alert">{list.error.message}</p>
      ) : list.isPending ? (
        <p role="status">Loading notes…</p>
      ) : list.data.notes.length ? (
        list.data.notes.map((n) => (
          <section className="panel row" key={n.id}>
            <div>
              <h2>{n.title}</h2>
              <p>
                {n.done ? "Done" : "Open"}
                {n.todos.length > 0 &&
                  ` · ${n.todos.filter((t) => t.done).length}/${n.todos.length} tasks`}
              </p>
              {n.characters.length > 0 && (
                <small>
                  {n.characters
                    .map((c) => c.server + " · " + c.name)
                    .join(", ")}
                </small>
              )}
            </div>
            <Button
              variant="outline"
              aria-label={"Edit " + n.title}
              onClick={() => setDraft(editable(n))}
            >
              Edit
            </Button>
          </section>
        ))
      ) : (
        <p>No matching notes.</p>
      )}
      {(offset > 0 || list.data?.next_offset != null) && (
        <nav className="actions" aria-label="Note pages">
          <Button
            variant="outline"
            disabled={!offset}
            onClick={() => setOffset(Math.max(0, offset - 50))}
          >
            Previous
          </Button>
          <Button
            variant="outline"
            disabled={list.data?.next_offset == null}
            onClick={() => {
              if (list.data?.next_offset != null)
                setOffset(list.data.next_offset);
            }}
          >
            Next
          </Button>
        </nav>
      )}
    </>
  );
}

function Editor({
  initial,
  csrf,
  roster,
  accessReady,
  accessError,
  onClose,
  onFinish,
}: {
  initial: Draft;
  csrf: string;
  roster: CharacterLink[];
  accessReady: boolean;
  accessError?: string;
  onClose: () => void;
  onFinish: () => Promise<void>;
}) {
  const [draft, setDraft] = useState(initial);
  const [task, setTask] = useState("");
  const [confirmDelete, setConfirmDelete] = useState(false);
  const url = "/api/notes/" + initial.id;
  const visibleIds = new Set(roster.map((c) => c.id));
  const characters = draft.characters.filter((id) => visibleIds.has(id));
  const reminders = draft.reminders.filter(
    (r) => r.character === null || characters.includes(r.character),
  );
  const mutate = useMutation({
    mutationFn: async (remove: boolean) => {
      const headers = {
        "Content-Type": "application/json",
        "X-CSRF-Token": csrf,
      };
      if (remove)
        await api<void>(url + "?revision=" + draft.revision, {
          method: "DELETE",
          headers,
        });
      else
        await api<Note>(url, {
          method: "PUT",
          headers,
          body: JSON.stringify({
            ...draft,
            characters,
            reminders,
          }),
        });
    },
    onSuccess: onFinish,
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
    <>
      <h1>{draft.revision ? "Edit note" : "New note"}</h1>
      <form
        className="panel stack note-editor"
        onSubmit={(e) => {
          e.preventDefault();
          if (accessReady) mutate.mutate(false);
        }}
      >
        <label>
          Title
          <input
            required
            maxLength={180}
            value={draft.title}
            onChange={(e) => setDraft({ ...draft, title: e.target.value })}
          />
        </label>
        <label>
          Text
          <textarea
            rows={5}
            maxLength={16000}
            value={draft.body}
            onChange={(e) => setDraft({ ...draft, body: e.target.value })}
          />
        </label>
        <fieldset>
          <legend>To-dos</legend>
          {draft.todos.map((t) => (
            <div className="row" key={t.id}>
              <label>
                <input
                  type="checkbox"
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
                />{" "}
                {t.text}
              </label>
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
                maxLength={240}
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
            checked={draft.done}
            onChange={(e) => setDraft({ ...draft, done: e.target.checked })}
          />{" "}
          Done
        </label>
        {accessError && <p role="alert">{accessError}</p>}
        {mutate.error && <p role="alert">{mutate.error.message}</p>}
        <div className="actions">
          <Button
            disabled={!accessReady || mutate.isPending || !draft.title.trim()}
            type="submit"
          >
            Save note
          </Button>
          <Button
            variant="outline"
            type="button"
            disabled={mutate.isPending}
            onClick={onClose}
          >
            Cancel
          </Button>
          {draft.revision > 0 && !confirmDelete && (
            <Button
              variant="outline"
              type="button"
              onClick={() => setConfirmDelete(true)}
            >
              Delete note
            </Button>
          )}
        </div>
        {confirmDelete && (
          <div role="group" aria-label="Confirm deletion">
            <p>Delete “{initial.title}” and its tasks?</p>
            <div className="actions">
              <Button
                type="button"
                disabled={mutate.isPending}
                onClick={() => mutate.mutate(true)}
              >
                Confirm deletion
              </Button>
              <Button
                type="button"
                variant="outline"
                onClick={() => setConfirmDelete(false)}
              >
                Keep note
              </Button>
            </div>
          </div>
        )}
      </form>
    </>
  );
}
