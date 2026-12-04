import { botActions } from "./lib/commands";
import { useEffect, useRef, useState, type FormEvent } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { api, readableQueryData } from "./lib/api";
import { commandActionCopy } from "./lib/console-copy";
import { commandReceiptStatus } from "./lib/console-events";
import { type SchedulePreviewDraft, useLiveView } from "./lib/live-views";
import { useCopy, useLocale } from "./lib/locale";
import { advanceSavedScheduleDraft } from "./lib/schedule-draft";
import {
  scheduleClock, scheduleClockPattern, scheduleCopy, scheduleOccurrence, schedulePresets, schedulePresetIds,
  schedulePreset, scheduleRecurrence, weekdayName,
} from "./lib/schedule-copy";
import { useSession } from "./lib/session";
import { RequestErrorText } from "./request-error-text";
import { GroupedCharacterSelect } from "./roster-character-choices";

interface Target {
  id: number;
  name: string;
  server: string;
  binding: string;
}
interface Schedule {
  id: string;
  revision: number;
  character: number | null;
  all_owned: boolean;
  available: boolean;
  action: string;
  time: string;
  days: number[];
  timezone: string;
  timezone_supported?: boolean;
  enabled: boolean;
  next_at: number | null;
  next_utc_offset_seconds?: number | null;
  last_at: number | null;
  last_utc_offset_seconds?: number | null;
  last_count: number | null;
}
interface SchedulePreview {
  scope: "all_owned" | "character";
  character: Target | null;
  timezone: string;
  selected_count: number;
  eligible_now: number;
  next_at: number | null;
  utc_offset_seconds: number | null;
}
type Draft = Pick<
  Schedule,
  "id" | "revision" | "action" | "time" | "days" | "timezone" | "enabled"
> & { target: string; targetBinding: string | null };
type ScheduleNotice = "removed" | "paused" | "resumed" | "updated" | "added";
const actions = botActions;
const browserZone = Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC";
function blank(): Draft {
  return {
    id: crypto.randomUUID(),
    revision: 0,
    action: "return_to_town",
    time: "00:00",
    timezone: browserZone,
    days: [...schedulePresets.everyDay],
    enabled: true,
    target: "all",
    targetBinding: null,
  };
}
function fromSchedule(s: Schedule, target: Target | undefined): Draft {
  return {
    id: s.id,
    revision: s.revision,
    action: s.action,
    time: s.time,
    days: s.days,
    timezone: s.timezone,
    enabled: s.enabled,
    target: s.all_owned ? "all" : target ? String(target.id) : "",
    targetBinding: target?.binding ?? null,
  };
}
function scheduleFields(draft: Draft): SchedulePreviewDraft {
  return {
    scope: draft.target === "all" ? "all_owned" : "character",
    character: draft.target === "all" ? null : Number(draft.target),
    target_binding: draft.targetBinding,
    action: draft.action,
    time: draft.time,
    days: draft.days,
    timezone: draft.timezone,
    enabled: draft.enabled,
  };
}

function LocalClock() {
  const locale = useLocale();
  const t = useCopy(scheduleCopy);
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    const timer = window.setTimeout(
      () => setNow(Date.now()),
      60000 - (Date.now() % 60000),
    );
    return () => window.clearTimeout(timer);
  }, [now]);
  return (
    <p>
      {t("clock", {
        time: new Intl.DateTimeFormat(locale, { hour: "numeric", minute: "2-digit", timeZone: browserZone }).format(now),
        zone: browserZone,
      })}
    </p>
  );
}

interface ScheduleReceipt {
  id: string;
  name: string;
  server: string;
  action: string;
  status: string;
  arrival_observed?: boolean;
}

function ScheduleReceipts({ id, at, scope }: { id: string; at: number; scope: string | null }) {
  const locale = useLocale();
  const t = useCopy(scheduleCopy);
  const actionLabel = useCopy(commandActionCopy);
  const key = ["schedule-receipts", scope, id];
  const live = useLiveView({ topic: "schedule_run", schedule: id }, key, scope !== null);
  const result = useQuery<{ at: number | null; commands: ScheduleReceipt[] }>({
    meta: { characterAccess: true },
    queryKey: key,
    enabled: (query) => scope !== null && (!live || query.state.data === undefined),
    queryFn: ({ signal }) =>
      api<{ at: number | null; commands: ScheduleReceipt[] }>(
        `/api/schedules/${id}/receipts`, { signal, cacheScope: scope },
      ),
    refetchInterval: !live && scope !== null ? 5000 : false,
  });
  const run = readableQueryData(result);
  if (!run && result.isError) return <p role="alert"><RequestErrorText error={result.error} /></p>;
  if (!run || run.at !== at)
    return <p role="status">{t("loadingResults")}</p>;
  if (run.commands.length === 0)
    return <p>{t("noResults")}</p>;
  return (
    <ul aria-label={t("commandResults")}>
      {run.commands.map((command) => (
        <li key={command.id}>
          {command.server} · {command.name} — {Object.hasOwn(commandActionCopy, command.action)
            ? actionLabel(command.action as keyof typeof commandActionCopy) : t("unknownAction")} (
          {commandReceiptStatus(command.action, command.status, locale, command.arrival_observed)})
        </li>
      ))}
    </ul>
  );
}

export function Schedules({ csrf }: { csrf: string }) {
  const locale = useLocale();
  const t = useCopy(scheduleCopy);
  const actionLabel = useCopy(commandActionCopy);
  const [draft, setDraft] = useState<Draft>(blank);
  const formRef = useRef<HTMLFormElement>(null);
  const [invalidTime, setInvalidTime] = useState(false);
  const [expanded, setExpanded] = useState<string | null>(null);
  const client = useQueryClient();
  const session = useSession();
  const scope = session.data?.cache_scope ?? null;
  const [notice, setNotice] = useState<ScheduleNotice | null>(null);
  const key = ["schedules", scope];
  const live = useLiveView({ topic: "schedule_list" }, key, scope !== null);
  const result = useQuery<{ schedules: Schedule[]; characters: Target[] }>({
    meta: { characterAccess: true },
    queryKey: key,
    enabled: (query) => scope !== null && (!live || query.state.data === undefined),
    queryFn: ({ signal }) =>
      api<{ schedules: Schedule[]; characters: Target[] }>("/api/schedules", { signal, cacheScope: scope }),
    refetchInterval: !live && scope !== null ? 10000 : false,
  });
  const list = readableQueryData(result);
  const editable = scope !== null && !!csrf && !session.data?.user?.locked;
  const canWrite = editable && !result.isError;
  const writeOptions = {
    headers: { "Content-Type": "application/json", "X-CSRF-Token": csrf },
    cacheScope: scope,
  };
  const change = useMutation({
    mutationFn: async (
      action:
        { kind: "save"; data: Draft }
        | { kind: "toggle"; data: Schedule }
        | { kind: "delete"; data: Schedule },
    ): Promise<{ notice: ScheduleNotice; revision?: number }> => {
      const { data } = action;
      if (action.kind === "delete") {
        await api(`/api/schedules/${data.id}?revision=${data.revision}`, {
          method: "DELETE",
          ...writeOptions,
        });
        return { notice: "removed" };
      }
      if (action.kind === "toggle") {
        await api(`/api/schedules/${data.id}`, {
          method: "PATCH",
          ...writeOptions,
          body: JSON.stringify({ revision: data.revision, enabled: !data.enabled }),
        });
        return { notice: data.enabled ? "paused" : "resumed" };
      }
      const d = action.data;
      const saved = await api<{ revision: number }>(`/api/schedules/${d.id}`, {
        method: "PUT",
        ...writeOptions,
        body: JSON.stringify({ revision: d.revision, ...scheduleFields(d) }),
      });
      return { notice: d.revision ? "updated" : "added", revision: saved.revision };
    },
    onSuccess: async ({ notice, revision }, action) => {
      setNotice(notice);
      await client.invalidateQueries({ queryKey: key, exact: true });
      if (action.kind === "save" && revision !== undefined) {
        setDraft((current) => advanceSavedScheduleDraft(current, action.data, revision) ?? blank());
      }
    },
    onError: () => client.invalidateQueries({ queryKey: key, exact: true }),
  });
  function patch(values: Partial<Draft>) {
    setDraft((d) => ({ ...d, ...values }));
    setNotice(null);
    if (values.time !== undefined) setInvalidTime(false);
  }
  const currentTarget = list?.characters.find((target) => String(target.id) === draft.target);
  const targetChanged = currentTarget !== undefined && currentTarget.binding !== draft.targetBinding;
  const targetAllowed = draft.target === "all" || (draft.targetBinding !== null && currentTarget?.binding === draft.targetBinding);
  const editChanged = draft.revision > 0 && list != null
    && list.schedules.find((saved) => saved.id === draft.id)?.revision !== draft.revision;
  const draftBody = JSON.stringify(scheduleFields(draft));
  const [previewBody, setPreviewBody] = useState(draftBody);
  useEffect(() => {
    const timer = window.setTimeout(() => setPreviewBody(draftBody), 250);
    return () => window.clearTimeout(timer);
  }, [draftBody]);
  const completeDraft = editable && list !== undefined && !editChanged && targetAllowed && scheduleClockPattern.test(draft.time)
    && draft.days.length > 0 && draft.timezone.trim().length > 0;
  const previewReady = completeDraft && draftBody === previewBody;
  const previewKey = ["schedule-preview", scope, previewBody];
  const previewLive = useLiveView({ topic: "schedule_preview", draft: JSON.parse(previewBody) as SchedulePreviewDraft },
    previewKey, previewReady);
  const preview = useQuery<SchedulePreview>({
    meta: { characterAccess: true },
    queryKey: previewKey,
    enabled: (query) => previewReady && (!previewLive || query.state.data === undefined),
    queryFn: ({ signal }) => api<SchedulePreview>("/api/schedules/preview", {
      method: "POST", ...writeOptions, body: previewBody, signal,
    }),
    refetchInterval: previewReady && !previewLive ? 15_000 : false,
    refetchOnWindowFocus: !previewLive,
    retry: false,
  });
  const previewData = previewReady ? readableQueryData(preview) : undefined;
  const previewTarget = previewData?.scope === "all_owned" ? t("everyOwned")
    : previewData?.character ? `${previewData.character.server} · ${previewData.character.name}` : t("missingCharacter");
  function submit(e: FormEvent) {
    e.preventDefault();
    if (canWrite && !editChanged && targetAllowed && !change.isPending && draft.days.length)
      change.mutate({ kind: "save", data: draft });
  }
  const preset = schedulePreset(draft.days);
  return (
    <>
      <div className="page-header">
        <div>
          <h1>{t("title")}</h1>
          <p>{t("intro")}</p>
        </div>
      </div>
      <div className="workspace-form-list">
        <form ref={formRef} onSubmit={submit} className="panel stack" tabIndex={-1}>
          <h2>{t(draft.revision ? "editSchedule" : "newSchedule")}</h2>
          <label>
            {t("who")}
            <GroupedCharacterSelect characters={list?.characters}
              value={targetAllowed ? draft.target : ""}
              required
              onChange={(e) => {
                const target = e.target.value;
                const choice = list?.characters.find((candidate) => String(candidate.id) === target);
                patch({ target, targetBinding: choice?.binding ?? null });
              }}
            >
              <option value="">{t("chooseTarget")}</option>
              <option value="all">{t("everyOwned")}</option>
            </GroupedCharacterSelect>
          </label>
          {draft.target && !targetAllowed && !editChanged && result.isSuccess &&
            <p role="status">{t(targetChanged ? "reviewTarget" : "controlTarget")}</p>}
          {editChanged && <p role="status">{t("editChanged")}</p>}
          <label>
            {t("what")}
            <select
              value={draft.action}
              onChange={(e) => patch({ action: e.target.value })}
            >
              {actions.map((action) => (
                <option key={action} value={action}>
                  {actionLabel(action)}
                </option>
              ))}
            </select>
          </label>
          <div className="schedule-form-pair">
            <label>
              {t("at")}
              <input
                type="text"
                pattern={scheduleClockPattern.source}
                placeholder="HH:MM"
                title={t("hourFormat")}
                maxLength={5}
                required
                aria-invalid={invalidTime || undefined}
                aria-describedby={invalidTime ? "invalid-schedule-time" : undefined}
                value={draft.time}
                onChange={(e) => patch({ time: e.target.value })}
                onInvalid={(e) => {
                  e.preventDefault();
                  setInvalidTime(true);
                  e.currentTarget.focus();
                }}
              />
            </label>
            <label>
              {t("on")}
              <select
                value={preset}
                onChange={(e) => {
                  const selected = schedulePresetIds.find((id) => id === e.target.value);
                  if (selected) patch({ days: [...schedulePresets[selected]] });
                }}
              >
                {schedulePresetIds.map((id) => (
                  <option key={id} value={id}>{t(id)}</option>
                ))}
                <option value="custom" disabled>{t("custom")}</option>
              </select>
            </label>
          </div>
          {invalidTime && <p id="invalid-schedule-time" role="alert">{t("invalidTime")}</p>}
          <div className="schedule-day-pills" role="group" aria-label={t("repeatDays")}>
            {schedulePresets.everyDay.map((day) => (
              <label className="schedule-day-pill" key={day}>
                <input
                  type="checkbox"
                  checked={draft.days.includes(day)}
                  aria-label={weekdayName(day, locale, "long")}
                  onChange={(e) =>
                    patch({
                      days: e.target.checked
                        ? [...draft.days, day].sort((a, b) => a - b)
                        : draft.days.filter((d) => d !== day),
                    })
                  }
                />
                <span>{weekdayName(day, locale)}</span>
              </label>
            ))}
          </div>
          <label>
            {t("zone")}
            <input
              required
              maxLength={100}
              value={draft.timezone}
              onChange={(e) => patch({ timezone: e.target.value })}
            />
          </label>
          <LocalClock />
          <label className="checkbox-option">
            <input
              type="checkbox"
              checked={draft.enabled}
              onChange={(e) => patch({ enabled: e.target.checked })}
            />
            {t("enabled")}
          </label>
          {completeDraft && <p role="status" className="schedule-item-meta">
            {previewReady && !previewData && preview.isError ? <RequestErrorText error={preview.error} /> : previewData ? <>
              {previewTarget} · {previewData.next_at === null ? t("pausedState") : t("nextRun", {
                time: `${scheduleOccurrence(previewData.next_at, previewData.timezone, locale,
                  previewData.utc_offset_seconds)} (${previewData.timezone})`,
              })}<br />
              {t("eligibleNow", {
                count: previewData.eligible_now.toLocaleString(locale), total: previewData.selected_count.toLocaleString(locale),
              })}
            </> : t("previewLoading")}
          </p>}
          <div className="actions">
            <Button
              type="submit"
              disabled={!canWrite || editChanged || change.isPending || !targetAllowed || !draft.days.length}
            >
              {t(draft.revision ? "saveChanges" : "addSchedule")}
            </Button>
            {draft.revision > 0 && (
              <Button
                type="button"
                variant="outline"
                onClick={() => { setDraft(blank()); setInvalidTime(false); }}
              >
                {t("cancelEdit")}
              </Button>
            )}
          </div>
          {notice && <p role="status">{t(notice)}</p>}
          {change.error && <p role="alert"><RequestErrorText error={change.error} /></p>}
        </form>
        <section className="panel" aria-labelledby="schedules-list-heading">
          <div className="row">
            <h2 id="schedules-list-heading">
              {t("mySchedules")}{" "}
              {list && (
                <span className="badge">{list.schedules.length.toLocaleString(locale)}</span>
              )}
            </h2>
          </div>
          {!list && result.isError ? (
            <p role="alert"><RequestErrorText error={result.error} /></p>
          ) : !list ? (
            <p role="status">{t("loading")}</p>
          ) : !list.schedules.length ? (
            <p>{t("empty")}</p>
          ) : (
            <div className="divided-list">
              {list.schedules.map((s) => {
                const timezoneUnavailable = s.timezone_supported === false;
                const c = list.characters.find(
                  (c) => c.id === s.character,
                );
                const name = s.all_owned
                  ? t("everyOwned")
                  : c
                    ? `${c.server} · ${c.name}`
                    : t("missingCharacter");
                const editingThis = draft.revision > 0 && draft.id === s.id;
                return (
                  <article className={editingThis ? "stack schedule-item-editing" : "stack"} key={s.id}>
                    <div className="list-row">
                      <div>
                        <div className="actions">
                          <strong>{Object.hasOwn(commandActionCopy, s.action)
                            ? actionLabel(s.action as keyof typeof commandActionCopy) : t("unknownAction")}</strong>
                          <span className="badge" data-tone={timezoneUnavailable ? "warn" : s.enabled ? "ok" : undefined}>
                            {t(timezoneUnavailable ? "timezoneUnavailable" : s.enabled ? "enabled" : "pausedState")}
                          </span>
                        </div>
                        <p className="schedule-item-meta">
                          {name} · {t("runTime", { time: scheduleClock(s.time, locale), days: scheduleRecurrence(s.days, locale), zone: s.timezone })}
                          {s.next_at !== null && <> · {t("nextRun", {
                            time: scheduleOccurrence(s.next_at, s.timezone, locale, s.next_utc_offset_seconds),
                          })}</>}
                        </p>
                        {timezoneUnavailable && <p className="schedule-item-meta">{t("repairTimezone")}</p>}
                        <p className={s.last_at !== null ? "schedule-item-run" : "schedule-item-meta"}>
                          {s.last_at === null
                            ? t("notRun")
                            : t("lastRun", { time: scheduleOccurrence(s.last_at, s.timezone, locale, s.last_utc_offset_seconds) })}
                          {s.last_count !== null && s.last_at !== null && <> · {t("queued", { count: s.last_count.toLocaleString(locale) })}</>}
                        </p>
                      </div>
                      <div className="actions">
                        {s.last_at !== null && s.available && (
                          <Button
                            size="sm"
                            variant="ghost"
                            aria-expanded={expanded === s.id}
                            onClick={() =>
                              setExpanded(expanded === s.id ? null : s.id)
                            }
                          >
                            {t(expanded === s.id ? "hideResults" : "results")}
                          </Button>
                        )}
                        <Button
                          size="sm"
                          variant={editingThis ? "secondary" : "outline"}
                          aria-pressed={editingThis}
                          disabled={!canWrite || change.isPending}
                          onClick={() => {
                            setDraft(fromSchedule(s, c));
                            setNotice(null);
                            setInvalidTime(false);
                            formRef.current?.scrollIntoView({ behavior: "smooth", block: "nearest" });
                            formRef.current?.focus({ preventScroll: true });
                          }}
                        >
                          {t("edit")}
                        </Button>
                        <Button
                          size="sm"
                          variant="outline"
                          disabled={!canWrite || (!s.enabled && (!s.available || timezoneUnavailable)) || change.isPending}
                          onClick={() =>
                            change.mutate({ kind: "toggle", data: s })
                          }
                        >
                          {t(s.enabled ? "pause" : "resume")}
                        </Button>
                        <Button
                          size="sm"
                          variant="ghost"
                          disabled={!canWrite || change.isPending}
                          onClick={() =>
                            change.mutate({ kind: "delete", data: s })
                          }
                        >
                          {t("remove")}
                        </Button>
                      </div>
                    </div>
                    {expanded === s.id && s.last_at !== null && s.available && (
                      <ScheduleReceipts id={s.id} at={s.last_at} scope={scope} />
                    )}
                  </article>
                );
              })}
            </div>
          )}
        </section>
      </div>
    </>
  );
}
