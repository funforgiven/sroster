import { useEffect, useId, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { alertCopy } from "./lib/alert-copy";
import { readableQueryData, api, post } from "./lib/api";
import { useLiveView } from "./lib/live-views";
import { useCopy, useLocale } from "./lib/locale";
import { notesCopy, reminderDescription } from "./lib/notes-copy";
import { formatReminderClock, reminderClockOccurrences } from "./lib/reminder-clock";
import { resolveReminderTarget } from "./lib/reminder-target";
import { shellCopy } from "./lib/shell-copy";
import { useSession } from "./lib/session";
import { RequestErrorText } from "./request-error-text";
import { GroupedCharacterSelect } from "./roster-character-choices";

const kinds = ["time", "level", "gold", "death", "offline", "bot_stop"] as const;
type Kind = typeof kinds[number];
type OfflineCause = "game_disconnect" | "report_timeout";
export interface Reminder {
  id: string;
  kind: Kind;
  character: number | null;
  threshold: number | null;
  fired?: number | null;
  cause?: OfflineCause | null;
}
type Character = { id: number; name: string; server: string };

export function ReminderFields({
  value,
  onChange,
  characters,
}: {
  value: Reminder[];
  onChange: (value: Reminder[]) => void;
  characters: Character[];
}) {
  const t = useCopy(notesCopy);
  const shell = useCopy(shellCopy);
  const locale = useLocale();
  const [kind, setKind] = useState<Kind>("time");
  const [target, setTarget] = useState<number>();
  const [clockTarget, setClockTarget] = useState<number | null>(null);
  const [amount, setAmount] = useState("");
  const fieldId = useId();
  const clockHelpId = `${fieldId}-help`;
  const [clockChoice, setClockChoice] = useState<number>();
  const [time, setTime] = useState(() => {
    const local = new Date(Date.now() + 3_600_000);
    return new Date(local.getTime() - local.getTimezoneOffset() * 60_000)
      .toISOString()
      .slice(0, 16);
  });
  const clock = kind === "time";
  const occurrences = clock ? reminderClockOccurrences(time) : null;
  const timestamps = occurrences?.status === "ready" ? occurrences.timestamps : [];
  const repeated = timestamps.length > 1;
  const clockAt = repeated ? timestamps.find((at) => at === clockChoice) : timestamps[0];
  const clockError = occurrences?.status === "skipped" ? t("clockSkipped")
    : occurrences?.status === "invalid" ? t("clockInvalid") : undefined;
  const clockHelp = clockError ?? (clockAt !== undefined ? t("clockAt", { time: formatReminderClock(clockAt, locale) })
    : repeated ? t("clockRepeated") : undefined);
  const selection = resolveReminderTarget(clock ? clockTarget : target, characters, clock);
  const selected = selection.status === "ready" ? selection.character : null;
  const unavailable = selection.status === "unavailable";
  useEffect(() => {
    // Preserve the default shown for a sole linked character if the links later change.
    if (!clock && target === undefined && selected !== null) setTarget(selected);
  }, [clock, selected, target]);
  const number = clock ? clockAt ?? NaN : /^[0-9]+$/.test(amount.trim()) ? Number(amount) : NaN;
  const numeric = kind === "level" || kind === "gold";
  const valid = selection.status === "ready" &&
    (clock
      ? clockAt !== undefined
      : selected !== null &&
        (!numeric ||
          (Number.isSafeInteger(number) &&
            number >= (kind === "level" ? 1 : 0) &&
            (kind !== "level" || number <= 255))));
  function add() {
    if (!valid || value.length >= 50) return;
    onChange([
      ...value,
      {
        id: crypto.randomUUID(),
        kind,
        character: selected,
        threshold: kind === "time" || numeric ? number : null,
      },
    ]);
    setAmount("");
  }
  return (
    <fieldset className="note-reminders">
      <legend>{shell("reminders")}</legend>
      {value.map((r) => (
        <div className="row" key={r.id}>
          <span id={`${fieldId}-summary-${r.id}`}>
            {reminderDescription(r.cause ?? r.kind, r.threshold, locale)}
            {r.character != null &&
              " · " +
                (characters.find((c) => c.id === r.character)?.name ??
                  t("unlinked"))}
            {r.fired ? ` · ${t("delivered")}` : ""}
          </span>
          <Button
            type="button"
            variant="outline"
            aria-describedby={`${fieldId}-summary-${r.id}`}
            onClick={() => onChange(value.filter((i) => i.id !== r.id))}
          >
            {t("removeReminder")}
          </Button>
        </div>
      ))}
      <div className="note-reminder-fields">
        <label htmlFor={`${fieldId}-type`}>
          {t("reminderType")}
          <select
            id={`${fieldId}-type`}
            value={kind}
            onChange={(e) => {
              setKind(e.target.value as Kind);
              setAmount("");
            }}
          >
            {kinds.map((option) => (
              <option key={option} value={option}>
                {t(option)}
              </option>
            ))}
          </select>
        </label>
        {(characters.length > 0 || (clock && unavailable)) && (
          <label htmlFor={`${fieldId}-character`}>
            {t(clock ? "optionalCharacter" : "reminderCharacter")}
            <GroupedCharacterSelect characters={characters} id={`${fieldId}-character`} value={selection.status === "ready" ? selected ?? "none" : ""} onChange={(e) => {
              const choice = e.target.value;
              if (!choice) return;
              if (clock) setClockTarget(choice === "none" ? null : Number(choice));
              else setTarget(Number(choice));
            }}>
              {(!clock || unavailable) && <option value="" disabled>{t("chooseReminderCharacter")}</option>}
              {clock && <option value="none">{t("noCharacter")}</option>}
            </GroupedCharacterSelect>
          </label>
        )}
        {clock && (
          <label htmlFor={`${fieldId}-date`}>
            {t("localTime")}
            <input
              id={`${fieldId}-date`}
              type="datetime-local"
              value={time}
              aria-invalid={!!clockError}
              aria-describedby={clockHelp ? clockHelpId : undefined}
              onChange={(e) => {
                setTime(e.target.value);
                setClockChoice(undefined);
              }}
            />
          </label>
        )}
        {repeated && (
          <label htmlFor={`${fieldId}-occurrence`}>
            {t("clockOccurrence")}
            <select id={`${fieldId}-occurrence`} value={clockAt ?? ""} aria-describedby={clockHelpId} onChange={(e) => setClockChoice(Number(e.target.value))}>
              <option value="" disabled>{t("chooseClockOccurrence")}</option>
              {timestamps.map((at) => <option key={at} value={at}>{formatReminderClock(at, locale)}</option>)}
            </select>
          </label>
        )}
        {numeric && selected !== null && (
          <label htmlFor={`${fieldId}-threshold`}>
            {t(kind === "level" ? "levelField" : "goldField")}
            <input
              id={`${fieldId}-threshold`}
              inputMode="numeric"
              value={amount}
              onChange={(e) => setAmount(e.target.value)}
            />
          </label>
        )}
      </div>
      <div className="actions">
        <Button
          type="button"
          variant="outline"
          disabled={!valid || value.length >= 50}
          onClick={add}
        >
          {t("addReminder")}
        </Button>
      </div>
      {!clock && !characters.length ? (
        <p>{t("linkForTrigger")}</p>
      ) : unavailable ? <p role="status">{t("reminderCharacterUnavailable")}</p> : null}
      {clockHelp && <p id={clockHelpId} role={clockError ? "alert" : "status"} className={clockError ? undefined : "muted"}>{clockHelp}</p>}
      <p className="muted">
        {t("reminderTiming", { zone: Intl.DateTimeFormat().resolvedOptions().timeZone || "UTC" })}
      </p>
    </fieldset>
  );
}
interface Notification {
  id: string;
  note: string;
  title: string;
  kind: Kind;
  cause: OfflineCause | null;
  character: string | null;
  server: string | null;
  threshold: number | null;
  fired: number;
  read: boolean;
}
export function useNotifications() {
  const scope = useSession(false).data?.cache_scope ?? null;
  const queryKey = ["notifications", scope];
  const live = useLiveView({ topic: "reminder_inbox" }, queryKey, scope !== null);
  return useQuery({
    meta: { characterAccess: true },
    queryKey,
    enabled: scope !== null && !live,
    queryFn: ({ signal }) =>
      api<{ unread: number; notifications: Notification[] }>(
        "/api/notifications",
        { signal, cacheScope: scope },
      ),
    refetchInterval: scope !== null && !live ? 5000 : false,
  });
}
export function Notifications({ csrf }: { csrf: string }) {
  const t = useCopy(notesCopy);
  const alerts = useCopy(alertCopy);
  const shell = useCopy(shellCopy);
  const locale = useLocale();
  const query = useNotifications();
  const data = readableQueryData(query);
  const client = useQueryClient();
  const read = useMutation({
    mutationFn: (n: Notification) =>
      post("/api/notifications/read", csrf, { note: n.note, id: n.id }),
    onSuccess: () => client.invalidateQueries({ queryKey: ["notifications"] }),
  });
  return (
    <>
      <div className="page-header">
        <div className="actions">
          <h1>{shell("notifications")}</h1>
          {!!data?.unread && (
            <span className="badge" data-tone="primary" data-dot>
              {data.unread.toLocaleString(locale)}
            </span>
          )}
        </div>
      </div>
      {read.error && <p role="alert"><RequestErrorText error={read.error} /></p>}
      {!data && query.isError ? (
        <p role="alert"><RequestErrorText error={query.error} /></p>
      ) : !data ? (
        <p role="status">{t("loadingNotifications")}</p>
      ) : data.notifications.length ? (
        <section className="panel">
          <div className="divided-list">
            {data.notifications.map((n) => (
              <div key={n.note + n.id} className="list-row">
                <div>
                  <div className="actions">
                    <strong>{n.title}</strong>
                    {!n.read && <span className="badge" data-tone="primary" data-dot>{alerts("unread")}</span>}
                  </div>
                  <p>
                    {reminderDescription(n.cause ?? n.kind, n.threshold, locale)}
                    {n.character && ` · ${n.server} · ${n.character}`}
                  </p>
                  <small>{new Date(n.fired * 1000).toLocaleString(locale)}</small>
                </div>
                {!n.read && (
                  <div className="actions">
                    <Button
                      variant="outline"
                      size="sm"
                      disabled={read.isPending}
                      onClick={() => read.mutate(n)}
                    >
                      {t("markRead")}
                    </Button>
                  </div>
                )}
              </div>
            ))}
          </div>
        </section>
      ) : (
        <section className="panel empty">
          <p>{t("noNotifications")}</p>
        </section>
      )}
    </>
  );
}
