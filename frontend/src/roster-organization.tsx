import { lazy, Suspense, useEffect, useId, useState } from "react";
import { GrantForm } from "./management";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import {
  ColumnPicker,
  useRosterColumns,
  initialColumns,
  columnTitle,
  columnCell,
} from "./roster-columns";
import { ColumnResize } from "./roster-column-resize";
import { defaultColumnWidth } from "./lib/roster-column-widths";
import { Button } from "./components/ui/button";
import { api, type Character } from "./lib/api";
import { useCopy, useLocale } from "./lib/locale";
import { rosterTableCopy } from "./lib/roster-table-copy";
import { canPerform } from "./lib/grant-permissions";
import { groupReviewScope } from "./lib/roster-group-actions";
import { rosterOrganizationPath, useRosterOrganization, type Organization, type RosterGroup } from "./lib/roster-organization";
import { RequestErrorText } from "./request-error-text";
import { RosterGroupActions } from "./roster-group-actions";

const RosterCommands = lazy(() =>
  import("./roster-commands").then((m) => ({ default: m.RosterCommands })),
);
const MarkButton = lazy(() => import("./history-mark"));

type Selection = {
  picked: ReadonlySet<number>;
  toggle: (rows: Character[], checked: boolean) => void;
};

function PickRows({
  rows,
  label,
  selection,
}: {
  rows: Character[];
  label: string;
  selection: Selection;
}) {
  const count = rows.filter((row) => selection.picked.has(row.id)).length;
  return (
    <input
      type="checkbox"
      aria-label={label}
      checked={rows.length > 0 && count === rows.length}
      disabled={!rows.length}
      ref={(input) => {
        if (input) input.indeterminate = count > 0 && count < rows.length;
      }}
      onChange={(event) => selection.toggle(rows, event.target.checked)}
    />
  );
}

function RosterTable({
  members,
  now,
  move,
  controls,
  selection,
}: {
  members: Character[];
  now: number;
  controls: ReturnType<typeof useRosterColumns>;
  selection?: Selection;
  move?: (first: number, second: number) => void;
}) {
  const t = useCopy(rosterTableCopy);
  const locale = useLocale();
  const tableId = useId();
  const settings = controls.query.data;
  const limits = settings?.width_limits;
  const dimensions = (settings?.visible ?? initialColumns).map((column) => ({
    column, width: controls.widths[column] ?? defaultColumnWidth(column),
  }));
  const width = dimensions.reduce((sum, track) => sum + track.width, 0) + (selection ? 44 : 0) + (move ? 112 : 0);
  return (
    <div className="table-scroll">
      <table id={tableId} className="roster-data-table" style={{ width }}>
        <colgroup>
          {selection && <col style={{ width: 44 }} />}
          {dimensions.map(({ column, width }) => <col key={column} style={{ width }} />)}
          {move && <col style={{ width: 112 }} />}
        </colgroup>
        <thead>
          <tr>
            {selection && <th scope="col" aria-label={t("selection")} />}
            {dimensions.map(({ column, width }) => (
              <th key={column} scope="col" className={controls.editable && limits ? "resizable-column" : undefined}>
                {columnTitle(column, locale)}
                {controls.editable && settings && limits && <ColumnResize
                  label={columnTitle(column, locale)} table={tableId} width={width} limits={limits}
                  revision={settings.revision} disabled={controls.save.isPending}
                  preview={(next, revision) => controls.previewWidth(column, next, revision)}
                  commit={(next, revision) => controls.commitWidth(column, next, revision)}
                />}
              </th>
            ))}
            {move && <th>{t("order")}</th>}
          </tr>
        </thead>
        <tbody>
          {members.map((m, index) => (
            <tr key={m.id}>
              {selection && (
                <td>
                  <PickRows
                    rows={[m]}
                    label={t("pickCharacter", { name: m.name, server: m.server })}
                    selection={selection}
                  />
                </td>
              )}
              {dimensions.map(({ column }) => (
                <td key={column}>{columnCell(column, m, now, locale)}</td>
              ))}
              {move && (
                <td className="move-controls">
                  {[-1, 1].map((step) => {
                    const neighbor = members[index + step];
                    return (
                      <Button
                        variant="outline"
                        key={step}
                        aria-label={t(step < 0 ? "up" : "down", { name: m.name })}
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
  edit,
  save,
  cancel,
  disabled,
  stale,
}: {
  group: RosterGroup;
  members: Character[];
  edit: (change: Partial<RosterGroup>) => void;
  save: (group: RosterGroup) => void;
  cancel: () => void;
  disabled: boolean;
  stale: boolean;
}) {
  const t = useCopy(rosterTableCopy);
  return (
    <form
      aria-label={t("groupEditor")}
      className="panel roster-editor"
      onSubmit={(event) => {
        event.preventDefault();
        if (!disabled && !stale && group.name.trim())
          save({ ...group, name: group.name.trim() });
      }}
    >
      <label>
        {t("groupName")}{" "}
        <input
          value={group.name}
          maxLength={80}
          required
          onChange={(event) => edit({ name: event.target.value })}
        />
      </label>
      <fieldset>
        <legend>{t("characters")}</legend>
        {members.map((m) => (
          <label className="checkbox-option" key={m.id}>
            <input
              type="checkbox"
              checked={group.members.includes(m.id)}
              onChange={(event) =>
                edit({ members: event.target.checked
                  ? [...group.members, m.id]
                  : group.members.filter((id) => id !== m.id) })
              }
            />
            {m.name} · {m.server}
          </label>
        ))}
      </fieldset>
      <p>{t("moveHelp")}</p>
      {stale && <p role="status">{t("groupReviewChanged")}</p>}
      <div className="actions">
        <Button type="submit" disabled={disabled || stale || !group.name.trim()}>
          {t("saveGroup")}
        </Button>
        <Button type="button" variant="outline" onClick={cancel}>
          {t("cancel")}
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
  const t = useCopy(rosterTableCopy);
  const locale = useLocale();
  const queries = useQueryClient();
  const controls = useRosterColumns(csrf);
  const { query: current, key: queryKey, live } = useRosterOrganization();
  const [picked, setPicked] = useState<Set<number>>(() => new Set());
  const [sharing, setSharing] = useState(false);
  const [arranging, setArranging] = useState(false);
  const [editor, setEditor] = useState<{ group: RosterGroup; revision: number } | null>(null);
  const [remove, setRemove] = useState<{ id: string; revision: number } | null>(null);
  const selected = members.filter((m) => picked.has(m.id));
  const allOwned =
    selected.length > 0 && selected.every((m) => m.access === "owner");
  useEffect(() => {
    const visible = new Set(members.map((m) => m.id));
    setPicked((old) =>
      [...old].every((id) => visible.has(id))
        ? old
        : new Set([...old].filter((id) => visible.has(id))),
    );
    setEditor((draft) => {
      if (!draft || draft.group.members.every((id) => visible.has(id))) return draft;
      return { ...draft, group: { ...draft.group, members: draft.group.members.filter((id) => visible.has(id)) } };
    });
  }, [members]);
  function toggle(rows: Character[], checked: boolean) {
    setSharing(false);
    setPicked((old) => {
      const next = new Set(old);
      for (const row of rows) {
        if (checked) next.add(row.id);
        else next.delete(row.id);
      }
      return next;
    });
  }
  const selection = { picked, toggle };
  const store = useMutation({
    mutationFn: (data: Organization) =>
      api<Organization>(rosterOrganizationPath, {
        method: "PUT",
        headers: { "Content-Type": "application/json", "X-CSRF-Token": csrf },
        body: JSON.stringify(data),
      }),
    onSuccess: async () => {
      void queries.invalidateQueries({ queryKey: ["daily-summary"] });
      void queries.invalidateQueries({ queryKey: ["gold-history"] });
      void queries.invalidateQueries({ queryKey: ["alert-groups"] });
      setEditor(null);
      setRemove(null);
      if (!live) await queries.invalidateQueries({ queryKey, exact: true });
    },
  });
  const org = current.isError ? undefined : current.data;
  if (!org)
    return (
      <>
        {current.error && <p role="alert"><RequestErrorText error={current.error} /></p>}
        <RosterTable controls={controls} members={members} now={now} />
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
  function saveGroup(group: RosterGroup) {
    if (!org || !editor || editor.revision !== org.revision) return;
    const participating = new Set(members.map(({ id }) => id));
    group = { ...group, members: group.members.filter((id) => participating.has(id)) };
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
      <div className="row roster-actions">
        <div className="actions">
          <label className="checkbox-option">
            <PickRows
              rows={ordered}
              label={t("pickEvery")}
              selection={selection}
            />
            {t("pickAll")}
          </label>
          {selected.length > 0 && (
            <>
              <span className="badge" data-tone="primary" role="status">{t("picked", { count: selected.length.toLocaleString(locale) })}</span>
              {allOwned && (
                <Button
                  variant="outline"
                  size="sm"
                  aria-expanded={sharing}
                  onClick={() => setSharing(!sharing)}
                >
                  {t("share")}
                </Button>
              )}
              <Button
                variant="outline"
                size="sm"
                onClick={() => {
                  setPicked(new Set());
                  setSharing(false);
                }}
              >
                {t("clear")}
              </Button>
            </>
          )}
        </div>
        <div className="actions">
          <ColumnPicker controls={controls} />
          <Button
            variant="outline"
            size="sm"
            aria-pressed={arranging}
            onClick={() => setArranging(!arranging)}
          >
            {t(arranging ? "doneArranging" : "arrange")}
          </Button>
          <Button
            variant="outline"
            size="sm"
            disabled={!!editor || store.isPending}
            onClick={() =>
              setEditor({
                revision: org.revision,
                group: {
                  id: crypto.randomUUID(),
                  name: "",
                  members: selected.map((m) => m.id),
                  collapsed: false,
                },
              })
            }
          >
            {t("newGroup")}
          </Button>
          {arranging && org.order.length > 0 && (
            <Button
              variant="outline"
              size="sm"
              disabled={!!editor || store.isPending}
              onClick={() => store.mutate({ ...org, order: [] })}
            >
              {t("defaultOrder")}
            </Button>
          )}
        </div>
      </div>
      {selected.length > 0 &&
        (["run_bot", "training_area", "social", "use_items"] as const).some((permission) => selected.every((m) => canPerform(m, permission))) && (
          <Suspense fallback={null}>
            {" "}
            <RosterCommands
              key={groupReviewScope(selected, selected.length)}
              members={selected}
              csrf={csrf}
            />
          </Suspense>
        )}
      {selected.length > 0 && (
        <Suspense fallback={null}>
          <MarkButton
            key={selected.map((c) => c.id).join(",")}
            characters={selected.map((c) => c.id)}
            csrf={csrf}
          />
        </Suspense>
      )}
      {sharing && allOwned && (
        <GrantForm
          scope="character"
          targets={selected}
          csrf={csrf}
          fromRoster
        />
      )}
      {store.error && (
        <p role="alert">
          <RequestErrorText error={store.error} />{" "}
          <Button
            variant="outline"
            onClick={() => {
              setEditor(null);
              setRemove(null);
              store.reset();
              void current.refetch();
            }}
          >
            {t("reloadSettings")}
          </Button>
        </p>
      )}
      {editor && (
        <GroupEditor
          key={editor.group.id}
          group={editor.group}
          members={ordered}
          disabled={store.isPending}
          stale={editor.revision !== org.revision}
          edit={(change) => setEditor((draft) => draft && { ...draft, group: { ...draft.group, ...change } })}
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
              <PickRows
                rows={rows}
                label={t("pickGroup", { name: group.name })}
                selection={selection}
              />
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
              <span className="badge">
                {t("onlineCount", { online: rows.filter((m) => m.online).length.toLocaleString(locale), total: rows.length.toLocaleString(locale) })}
              </span>
              <div className="actions">
                <RosterGroupActions id={group.id} name={group.name} count={group.members.length} members={rows}
                  csrf={csrf} pick={() => {
                    setSharing(false);
                    setPicked(new Set(rows.map((row) => row.id)));
                  }} />
                <Button
                  variant="outline"
                  size="sm"
                  disabled={!!editor || store.isPending}
                  onClick={() => setEditor({ revision: org.revision, group })}
                >
                  {t("editGroup")}
                </Button>
                {remove?.id === group.id ? (
                  <>
                    {remove.revision === org.revision ? <span>{t("removeQuestion")}</span>
                      : <span role="status">{t("groupReviewChanged")}</span>}
                    <Button
                      variant="outline"
                      size="sm"
                      disabled={store.isPending || !!editor || remove.revision !== org.revision}
                      onClick={() =>
                        store.mutate({
                          ...org,
                          revision: remove.revision,
                          groups: org.groups.filter((g) => g.id !== group.id),
                        })
                      }
                    >
                      {t("confirmRemoval")}
                    </Button>
                    <Button variant="outline" size="sm" onClick={() => setRemove(null)}>
                      {t("cancel")}
                    </Button>
                  </>
                ) : (
                  <Button
                    variant="outline"
                    size="sm"
                    disabled={!!editor || store.isPending}
                    onClick={() => setRemove({ id: group.id, revision: org.revision })}
                  >
                    {t("remove")}
                  </Button>
                )}
              </div>
            </div>
            {!group.collapsed &&
              (rows.length ? (
                <RosterTable
                  controls={controls}
                  members={rows}
                  selection={selection}
                  now={now}
                  move={canMove ? move : undefined}
                />
              ) : (
                <p>{t("noReports")}</p>
              ))}
          </section>
        );
      })}
      {ungrouped.length > 0 && (
        <>
          {org.groups.length > 0 && <h2>{t("ungrouped")}</h2>}
          <RosterTable
            controls={controls}
            members={ungrouped}
            selection={selection}
            now={now}
            move={canMove ? move : undefined}
          />
        </>
      )}
    </>
  );
}
