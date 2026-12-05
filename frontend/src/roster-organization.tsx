import { lazy, Suspense, useEffect, useLayoutEffect, useId, useState } from "react";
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
import {
  compactRosterWidth, defaultColumnWidth, distributeRosterColumns, fitRosterColumns,
} from "./lib/roster-column-widths";
import { Button } from "./components/ui/button";
import { api, readableQueryData, type Character } from "./lib/api";
import { useCopy, useLocale } from "./lib/locale";
import { rosterTableCopy } from "./lib/roster-table-copy";
import { canPerform } from "./lib/grant-permissions";
import { groupReviewScope } from "./lib/roster-group-actions";
import { rosterOrganizationPath, useRosterOrganization, type Organization, type RosterGroup } from "./lib/roster-organization";
import { organizeCharacters } from "./lib/roster-grouping";
import { RequestErrorText } from "./request-error-text";
import { GroupedCharacterChoices } from "./roster-character-choices";
import { RosterGroupActions } from "./roster-group-actions";
import { RosterSummary, useRosterTownReturns } from "./roster-summary";
import { SummarySettings, useSummaryPreferences } from "./roster-summary-settings";
import { rosterSummaryCopy, type SummaryPreferences } from "./lib/roster-summary";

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

const numericRosterColumns = new Set([
  "level", "xp_rate", "xp_per_hour", "xp_percent", "gold", "gold_per_hour", "sp_per_hour",
  "kill_count", "kills_per_hour", "session_deaths", "ping",
]);

function RosterTable({
  members,
  now,
  move,
  controls,
  selection,
  availableWidth,
  moveDisabled,
}: {
  members: Character[];
  now: number;
  controls: ReturnType<typeof useRosterColumns>;
  selection?: Selection;
  availableWidth: number | null;
  move?: (first: number, second: number) => void;
  moveDisabled?: boolean;
}) {
  const t = useCopy(rosterTableCopy);
  const locale = useLocale();
  const tableId = useId();
  const settings = controls.query.data;
  const limits = settings?.width_limits;
  const compact = compactRosterWidth(availableWidth);
  const resizeColumns = controls.resizeAvailable && !!limits;
  const selectionWidth = selection ? 44 : 0;
  const moveWidth = move ? (compact ? 88 : 112) : 0;
  const configured = (settings?.visible ?? initialColumns).map((column) => ({
    column, width: controls.widths[column] ?? defaultColumnWidth(column),
  }));
  const fixedWidth = selectionWidth + moveWidth;
  const fitted = fitRosterColumns(configured, settings?.required ?? ["character", "status"], availableWidth, fixedWidth);
  const dimensions = distributeRosterColumns(fitted, availableWidth, fixedWidth);
  const width = dimensions.reduce((sum, track) => sum + track.width, fixedWidth);
  const showServerWithName = compact && configured.some(({ column }) => column === "server")
    && !dimensions.some(({ column }) => column === "server");
  return (
    <div className="table-scroll">
      <table id={tableId} className="roster-data-table" data-compact={compact || undefined} style={{ width: compact ? "100%" : width }}>
        <colgroup>
          {selection && <col style={{ width: selectionWidth }} />}
          {dimensions.map(({ column, width }) => <col key={column} style={{ width }} />)}
          {move && <col style={{ width: moveWidth }} />}
        </colgroup>
        <thead>
          <tr>
            {selection && <th scope="col" aria-label={t("selection")} />}
            {dimensions.map(({ column }) => {
              const classes = [
                resizeColumns ? "resizable-column" : "",
                numericRosterColumns.has(column) ? "num" : "",
              ].filter(Boolean).join(" ") || undefined;
              return (
                <th key={column} scope="col" className={classes}>
                  {columnTitle(column, locale)}
                  {resizeColumns && settings && limits && <ColumnResize
                    label={columnTitle(column, locale)} table={tableId}
                    width={controls.widths[column] ?? defaultColumnWidth(column)} limits={limits}
                    revision={settings.revision} disabled={controls.save.isPending}
                    preview={(next, revision) => controls.previewWidth(column, next, revision)}
                    commit={(next, revision) => controls.commitWidth(column, next, revision)}
                  />}
                </th>
              );
            })}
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
                <td key={column} className={numericRosterColumns.has(column) ? "num" : undefined}>
                  {columnCell(column, m, now, locale)}
                  {column === "character" && showServerWithName && <small className="roster-inline-server">{m.server}</small>}
                </td>
              ))}
              {move && (
                <td className="move-controls">
                  {[-1, 1].map((step) => {
                    const neighbor = members[index + step];
                    return (
                      <Button
                        variant="outline"
                        size={compact ? "icon" : "default"}
                        key={step}
                        aria-label={t(step < 0 ? "up" : "down", { name: m.name })}
                        disabled={moveDisabled || !neighbor}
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
      className="panel roster-editor stack"
      onSubmit={(event) => {
        event.preventDefault();
        if (!disabled && !stale && group.name.trim())
          save({ ...group, name: group.name.trim() });
      }}
    >
      <label className="form-narrow">
        {t("groupName")}
        <input
          autoFocus
          value={group.name}
          maxLength={80}
          required
          onChange={(event) => edit({ name: event.target.value })}
        />
      </label>
      <fieldset>
        <legend>{t("characters")}</legend>
        <GroupedCharacterChoices characters={members} render={(m) => (
          <label className="checkbox-option">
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
        )} />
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
  label,
}: {
  members: Character[];
  now: number;
  csrf: string;
  label: string;
}) {
  const t = useCopy(rosterTableCopy);
  const summaryText = useCopy(rosterSummaryCopy);
  const locale = useLocale();
  const queries = useQueryClient();
  const { query: current, key: queryKey, live, scope } = useRosterOrganization();
  const [picked, setPicked] = useState<Set<number>>(() => new Set());
  const [sharing, setSharing] = useState(false);
  const [arranging, setArranging] = useState(false);
  const settings = useSummaryPreferences(scope, csrf);
  const [localView, setLocalView] = useState<SummaryPreferences["view"]>();
  const view = (settings.save.isPending ? settings.save.variables?.view : null) ?? localView ?? settings.data?.view ?? "summary";
  const showTable = arranging || view === "table";
  function setView(next: SummaryPreferences["view"]) {
    if (settings.editable && settings.data) {
      if (!settings.save.isPending && settings.data.view !== next) {
        setLocalView(undefined);
        settings.save.mutate({ ...settings.data, view: next });
      }
    } else setLocalView(next);
  }
  const returns = useRosterTownReturns(scope, !showTable && members.length > 0);
  const [editor, setEditor] = useState<{ group: RosterGroup; revision: number } | null>(null);
  const [remove, setRemove] = useState<{ id: string; revision: number } | null>(null);
  const [tableArea, setTableArea] = useState<HTMLElement | null>(null);
  const [availableWidth, setAvailableWidth] = useState<number | null>(null);
  const compact = compactRosterWidth(availableWidth);
  const controls = useRosterColumns(csrf, compact);
  useLayoutEffect(() => {
    if (!tableArea) return;
    const measure = () => {
      const width = tableArea.clientWidth - 2; // The table-scroll wrapper has two border pixels.
      setAvailableWidth(width > 0 ? width : null);
    };
    measure();
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(measure);
    observer.observe(tableArea);
    return () => observer.disconnect();
  }, [tableArea]);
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
        cacheScope: scope,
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
  const org = readableQueryData(current);
  const markAction = <Suspense key="roster-mark" fallback={null}>
    <MarkButton targets={org ? selected : []} csrf={csrf} draft="roster" />
  </Suspense>;
  const viewPicker = <><div className="segmented" role="group" aria-label={summaryText("view")}>
    <Button variant="ghost" size="sm" aria-pressed={!showTable} disabled={arranging}
      onClick={() => setView("summary")}>{summaryText("summary")}</Button>
    <Button variant="ghost" size="sm" aria-pressed={showTable}
      onClick={() => setView("table")}>{summaryText("table")}</Button>
  </div>
    {!showTable && <SummarySettings key={scope} controls={settings} members={members} observations={readableQueryData(returns)} />}
    {showTable && settings.save.error && <span role="alert"><RequestErrorText error={settings.save.error} /></span>}
  </>;
  const saved = settings.data;
  if (!saved) return <div className="roster-tables" role={settings.error ? "alert" : "status"}>
    {settings.error ? <RequestErrorText error={settings.error} /> : summaryText("loadingSettings")}
  </div>;
  const summary = (rows: Character[], selectable = true) => <RosterSummary members={rows}
    metrics={saved.visible} observations={readableQueryData(returns)}
    select={selectable ? (row) => <PickRows rows={[row]}
      label={t("pickCharacter", { name: row.name, server: row.server })} selection={selection} /> : undefined} />;
  if (!org)
    return (
      <section aria-label={label} className="roster-tables" ref={setTableArea}>
        {markAction}
        {current.error && <p role="alert"><RequestErrorText error={current.error} /></p>}
        {viewPicker}
        {showTable ? <RosterTable controls={controls} members={members} now={now} availableWidth={availableWidth} />
          : summary(members, false)}
      </section>
    );
  const { ordered, groups, ungrouped } = organizeCharacters(members, org);
  function move(first: number, second: number) {
    if (!org || editor || store.isPending) return;
    const ranked = new Set(org.order);
    const order = [
      ...org.order,
      ...members.map((m) => m.id).filter((id) => !ranked.has(id)),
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
  const moveDisabled = !!editor || store.isPending;
  return (
    <section aria-label={label} className="roster-tables" ref={setTableArea}>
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
          {viewPicker}
          {showTable && <ColumnPicker controls={controls} compact={compact} />}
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
      {markAction}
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
      {editor && !org.groups.some((g) => g.id === editor.group.id) && (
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
      {groups.map(({ group, members: rows }) => {
        const editingThisGroup = editor?.group.id === group.id;
        const presenceCount = {
          online: rows.filter((member) => member.online).length.toLocaleString(locale),
          total: rows.length.toLocaleString(locale),
        };
        return (
          <section
            className="roster-group"
            key={group.id}
            aria-label={group.name}
          >
            <div className="roster-group-heading">
              <div className="roster-group-heading-main">
                <PickRows
                  rows={rows}
                  label={t("pickGroup", { name: group.name })}
                  selection={selection}
                />
                <h2>
                  <button
                    className="group-title"
                    title={group.name}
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
                    <span aria-hidden="true">{group.collapsed ? "▸" : "▾"}</span>
                    <span className="group-title-name">{group.name}</span>
                  </button>
                </h2>
                <span className="badge">
                  {showTable ? t("onlineCount", presenceCount) : summaryText("groupPresence", presenceCount)}
                </span>
              </div>
              <div className="actions">
                <RosterGroupActions id={group.id} name={group.name} count={group.members.length} members={rows}
                  csrf={csrf} pick={() => {
                    setSharing(false);
                    setPicked(new Set(rows.map((row) => row.id)));
                  }} />
                <Button
                  variant="outline"
                  size="sm"
                  aria-expanded={editingThisGroup}
                  disabled={!!editor || store.isPending}
                  onClick={() => setEditor({ revision: org.revision, group })}
                >
                  {t("editGroup")}
                </Button>
                <Button
                  variant="outline"
                  size="sm"
                  disabled={!!editor || store.isPending || remove?.id === group.id}
                  onClick={() => setRemove({ id: group.id, revision: org.revision })}
                >
                  {t("remove")}
                </Button>
              </div>
            </div>
            {remove?.id === group.id && (
              <div className="panel row" role="region" aria-label={t("remove")}>
                {remove.revision === org.revision ? <span>{t("removeQuestion")}</span>
                  : <span role="status">{t("groupReviewChanged")}</span>}
                <div className="actions">
                  <Button
                    variant="destructive"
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
                </div>
              </div>
            )}
            {editingThisGroup && editor && (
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
            {!group.collapsed &&
              (rows.length ? showTable ? (
                <RosterTable
                  controls={controls}
                  members={rows}
                  selection={selection}
                  availableWidth={availableWidth}
                  now={now}
                  move={arranging ? move : undefined}
                  moveDisabled={moveDisabled}
                />
              ) : summary(rows) : (
                <p>{t("noReports")}</p>
              ))}
          </section>
        );
      })}
      {ungrouped.length > 0 && (
        <>
          {org.groups.length > 0 && <h2>{t("ungrouped")}</h2>}
          {showTable ? <RosterTable
            controls={controls}
            members={ungrouped}
            selection={selection}
            availableWidth={availableWidth}
            now={now}
            move={arranging ? move : undefined}
            moveDisabled={moveDisabled}
          /> : summary(ungrouped)}
        </>
      )}
    </section>
  );
}
