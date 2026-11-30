import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { Button } from "./components/ui/button";
import { api, type Character } from "./lib/api";
import { display } from "./measurements";

type Group = {
  id: string;
  name: string;
  members: number[];
  collapsed: boolean;
};
type Organization = { revision: number; order: number[]; groups: Group[] };
const path = "/api/roster/organization";
const queryKey = ["roster-organization"];

function RosterTable({
  members,
  now,
  move,
}: {
  members: Character[];
  now: number;
  move?: (first: number, second: number) => void;
}) {
  return (
    <div className="table-scroll">
      <table>
        <thead>
          <tr>
            {[
              "Character",
              "Server",
              "Status",
              "Level",
              "HP",
              "XP/min",
              "Camp",
              "Last report",
              ...(move ? ["Order"] : []),
            ].map((col) => (
              <th key={col}>{col}</th>
            ))}
          </tr>
        </thead>
        <tbody>
          {members.map((m, index) => (
            <tr key={m.id}>
              <td>
                <Link to="/characters/$id" params={{ id: String(m.id) }}>
                  {m.name}
                </Link>
              </td>
              <td>{m.server}</td>
              <td>
                <span className={m.online ? "online" : "stale"}>
                  {m.online ? "Online" : "Stale"}
                </span>
              </td>
              <td>{m.level}</td>
              <td>
                {display(m.hp)} / {display(m.hp_max)}
              </td>
              <td>
                {display(m.xp_rate == null ? null : Math.round(m.xp_rate))}
              </td>
              <td>{m.camp ?? "—"}</td>
              <td>{Math.max(0, now - m.received_at)}s ago</td>
              {move && (
                <td className="move-controls">
                  {[-1, 1].map((step) => {
                    const neighbor = members[index + step];
                    return (
                      <Button
                        variant="outline"
                        key={step}
                        aria-label={`Move ${m.name} ${step < 0 ? "up" : "down"}`}
                        disabled={!neighbor}
                        onClick={() => neighbor && move(m.id, neighbor.id)}
                      >
                        {step < 0 ? "↑" : "↓"}
                      </Button>
                    );
                  })}
                </td>
              )}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

function GroupEditor({
  group,
  members,
  save,
  cancel,
  disabled,
}: {
  group: Group;
  members: Character[];
  save: (group: Group) => void;
  cancel: () => void;
  disabled: boolean;
}) {
  const [name, setName] = useState(group.name);
  const [selected, setSelected] = useState(group.members);
  return (
    <form
      aria-label="Group editor"
      className="panel roster-editor"
      onSubmit={(event) => {
        event.preventDefault();
        if (name.trim())
          save({ ...group, name: name.trim(), members: selected });
      }}
    >
      <label>
        Group name{" "}
        <input
          value={name}
          maxLength={80}
          required
          onChange={(event) => setName(event.target.value)}
        />
      </label>
      <fieldset>
        <legend>Characters</legend>
        {members.map((m) => (
          <label key={m.id}>
            <input
              type="checkbox"
              checked={selected.includes(m.id)}
              onChange={(event) =>
                setSelected(
                  event.target.checked
                    ? [...selected, m.id]
                    : selected.filter((id) => id !== m.id),
                )
              }
            />
            {m.name} · {m.server}
          </label>
        ))}
      </fieldset>
      <p>Selected characters move here from their current group.</p>
      <div className="actions">
        <Button type="submit" disabled={disabled || !name.trim()}>
          Save group
        </Button>
        <Button type="button" variant="outline" onClick={cancel}>
          Cancel
        </Button>
      </div>
    </form>
  );
}

export function OrganizedRoster({
  members,
  now,
  csrf,
}: {
  members: Character[];
  now: number;
  csrf: string;
}) {
  const queries = useQueryClient();
  const current = useQuery({
    queryKey,
    queryFn: () => api<Organization>(path),
  });
  const [arranging, setArranging] = useState(false);
  const [editor, setEditor] = useState<{
    group: Group;
    revision: number;
  } | null>(null);
  const [remove, setRemove] = useState<string | null>(null);
  const store = useMutation({
    mutationFn: (data: Organization) =>
      api<Organization>(path, {
        method: "PUT",
        headers: { "Content-Type": "application/json", "X-CSRF-Token": csrf },
        body: JSON.stringify(data),
      }),
    onSuccess: (next) => {
      queries.setQueryData(queryKey, next);
      setEditor(null);
      setRemove(null);
    },
  });
  const org = current.data;
  if (!org)
    return (
      <>
        {current.error && <p role="alert">{current.error.message}</p>}
        <RosterTable members={members} now={now} />
      </>
    );
  const rank = new Map(org.order.map((id, i) => [id, i]));
  const ordered = [...members].sort(
    (a, b) => (rank.get(a.id) ?? rank.size) - (rank.get(b.id) ?? rank.size),
  );
  const assigned = new Set(org.groups.flatMap((group) => group.members));
  const ungrouped = ordered.filter((m) => !assigned.has(m.id));
  function move(first: number, second: number) {
    if (!org || store.isPending) return;
    const order = [
      ...org.order,
      ...members.map((m) => m.id).filter((id) => !rank.has(id)),
    ];
    const a = order.indexOf(first),
      b = order.indexOf(second);
    [order[a], order[b]] = [order[b], order[a]];
    store.mutate({ ...org, order });
  }
  function saveGroup(group: Group) {
    if (!org || !editor) return;
    const existing = org.groups.some((g) => g.id === group.id);
    const picked = new Set(group.members);
    const groups = org.groups.map((g) =>
      g.id === group.id
        ? group
        : { ...g, members: g.members.filter((id) => !picked.has(id)) },
    );
    store.mutate({
      ...org,
      revision: editor.revision,
      groups: existing ? groups : [...groups, group],
    });
  }
  const canMove = arranging && !editor && !store.isPending;
  return (
    <>
      <div className="actions roster-actions">
        <Button
          variant="outline"
          aria-pressed={arranging}
          onClick={() => setArranging(!arranging)}
        >
          {arranging ? "Finish arranging" : "Arrange roster"}
        </Button>
        <Button
          variant="outline"
          disabled={!!editor || store.isPending}
          onClick={() =>
            setEditor({
              revision: org.revision,
              group: {
                id: crypto.randomUUID(),
                name: "",
                members: [],
                collapsed: false,
              },
            })
          }
        >
          New group
        </Button>
        {arranging && org.order.length > 0 && (
          <Button
            variant="outline"
            disabled={!!editor || store.isPending}
            onClick={() => store.mutate({ ...org, order: [] })}
          >
            Use default order
          </Button>
        )}
      </div>
      {store.error && (
        <p role="alert">
          {store.error.message}{" "}
          <Button
            variant="outline"
            onClick={() => {
              setEditor(null);
              setRemove(null);
              store.reset();
              void current.refetch();
            }}
          >
            Reload settings
          </Button>
        </p>
      )}
      {editor && (
        <GroupEditor
          key={editor.group.id}
          group={editor.group}
          members={ordered}
          disabled={store.isPending}
          save={saveGroup}
          cancel={() => setEditor(null)}
        />
      )}
      {org.groups.map((group) => {
        const ids = new Set(group.members);
        const rows = ordered.filter((m) => ids.has(m.id));
        return (
          <section
            className="roster-group"
            key={group.id}
            aria-label={group.name}
          >
            <div className="roster-group-heading">
              <h2>
                <button
                  className="group-title"
                  aria-expanded={!group.collapsed}
                  disabled={store.isPending || !!editor}
                  onClick={() =>
                    store.mutate({
                      ...org,
                      groups: org.groups.map((g) =>
                        g.id === group.id
                          ? { ...g, collapsed: !g.collapsed }
                          : g,
                      ),
                    })
                  }
                >
                  <span aria-hidden="true">{group.collapsed ? "▸" : "▾"}</span>{" "}
                  {group.name}
                </button>
              </h2>
              <span>
                {rows.filter((m) => m.online).length} of {rows.length} online
              </span>
              <Button
                variant="outline"
                disabled={!!editor || store.isPending}
                onClick={() => setEditor({ revision: org.revision, group })}
              >
                Edit group
              </Button>
              {remove === group.id ? (
                <>
                  <span>Remove this group?</span>
                  <Button
                    variant="outline"
                    disabled={store.isPending}
                    onClick={() =>
                      store.mutate({
                        ...org,
                        groups: org.groups.filter((g) => g.id !== group.id),
                      })
                    }
                  >
                    Confirm removal
                  </Button>
                  <Button variant="outline" onClick={() => setRemove(null)}>
                    Cancel
                  </Button>
                </>
              ) : (
                <Button
                  variant="outline"
                  disabled={!!editor || store.isPending}
                  onClick={() => setRemove(group.id)}
                >
                  Remove group
                </Button>
              )}
            </div>
            {!group.collapsed &&
              (rows.length ? (
                <RosterTable
                  members={rows}
                  now={now}
                  move={canMove ? move : undefined}
                />
              ) : (
                <p>No reporting characters in this group.</p>
              ))}
          </section>
        );
      })}
      {ungrouped.length > 0 && (
        <>
          {org.groups.length > 0 && <h2>Ungrouped</h2>}
          <RosterTable
            members={ungrouped}
            now={now}
            move={canMove ? move : undefined}
          />
        </>
      )}
    </>
  );
}
