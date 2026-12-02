import {
  botActions,
  available,
  travelDescription,
  type TradeAction,
} from "./lib/commands";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { Button } from "./components/ui/button";
import { api, post, type Character } from "./lib/api";
import { useLiveView } from "./lib/live-views";
import { gameplayCopy, reverseCopy, reverseDestination } from "./lib/gameplay-copy";
import { commandActionLabel, commandReceiptStatus } from "./lib/console-events";
import { copyFor, useCopy, useLocale, type Locale } from "./lib/locale";
import {
  NativeSelectionCommand,
  profileLabel,
  type NativeChoiceParameters,
  type NativeSelection,
} from "./native-selection";
import { ReverseCommand, type ReverseParameters } from "./reverse-command";
import {
  NativeTransitionControls,
  type NativeTransitionAction, type TransitionParameters,
} from "./native-transition";
import { RequestErrorText } from "./request-error-text";
import { CharacterHeaderMore } from "./character-header-more";

interface Command {
  id: string;
  action: string;
  status: string;
  arrival_observed?: boolean;
  created: number;
  parameters?: { radius?: number; profile?: string; area?: string; player?: string; mode?: string; target?: string; skill_points?: number; guild?: string };
}
function commandLabel({ action, parameters }: Command, locale: Locale) {
  const t = copyFor(gameplayCopy, locale);
  switch (action) {
    case "set_training_radius":
      return t("setRadius", { radius: parameters?.radius?.toLocaleString(locale) ?? "—" });
    case "set_profile":
      if (typeof parameters?.profile === "string") {
        return t("changeProfile", { name: profileLabel(parameters.profile, locale) });
      }
      break;
    case "set_training_area":
      if (parameters?.area) return t("changeArea", { name: parameters.area });
      break;
    case "start_trace":
      if (parameters?.player) return t("tracePlayer", { name: parameters.player });
      break;
    case "reverse_return":
      if (parameters?.mode) return copyFor(reverseCopy, locale)("receipt", { destination: reverseDestination(parameters.mode, parameters.target, locale) });
      break;
    case "donate_guild_gp":
      if (parameters?.guild && parameters.skill_points != null)
        return t("donation", { count: parameters.skill_points.toLocaleString(locale), guild: parameters.guild });
      break;
    case "invite_guild_member":
      if (parameters?.player && parameters.guild)
        return t("invite", { name: parameters.player, guild: parameters.guild });
      break;
  }
  return commandActionLabel(action, locale);
}

function trainingArea(m: Character) {
  if (
    typeof m.profile !== "string" ||
    typeof m.camp_region !== "number" ||
    typeof m.camp_x !== "number" ||
    typeof m.camp_y !== "number" ||
    typeof m.radius !== "number"
  )
    return null;
  return {
    profile: m.profile,
    camp: typeof m.camp === "string" ? m.camp : null,
    camp_region: m.camp_region,
    camp_x: m.camp_x,
    camp_y: m.camp_y,
    radius: m.radius,
  };
}

type TradeParameters = { expected_profile: string; expected_loop_revision?: string };

function TradeControls({ character, disabled, send }: {
  character: Character;
  disabled: boolean;
  send: (action: TradeAction, parameters?: TradeParameters) => void;
}) {
  const t = useCopy(gameplayCopy);
  const locale = useLocale();
  const [startProfile, setStartProfile] = useState<string | null>(null);
  const profile = typeof character.profile === "string" ? character.profile : null;
  const start = character.start_trade_controls === true;
  const stop = character.stop_trade_controls === true;
  const startAllowed = start && !disabled && profile !== null && character.dead !== true && character.trading !== true
    && character.trade_loop?.runs !== 0;
  const confirming = profile !== null && startAllowed && startProfile === profile;
  if (!start && !stop) return <p>{t("tradeUnavailable")}</p>;
  return <div className="actions" aria-label={t("tradeCommands")}>
    {start && <Button type="button" variant="outline" disabled={!startAllowed}
      onClick={() => setStartProfile(profile)}>{commandActionLabel("start_trade", locale)}</Button>}
    {stop && <Button type="button" variant="outline" disabled={disabled || character.trading === false}
      onClick={() => { setStartProfile(null); send("stop_trade"); }}>{commandActionLabel("stop_trade", locale)}</Button>}
    {confirming && <>
      <p role="status">{t("tradeStart", { profile: profileLabel(profile, locale), name: character.name })}</p>
      <Button type="button" onClick={() => {
        setStartProfile(null);
        send("start_trade", { expected_profile: profile, expected_loop_revision: character.trade_loop?.revision });
      }}>{t("confirmStart")}</Button>
      <Button type="button" variant="outline" onClick={() => setStartProfile(null)}>{t("cancel")}</Button>
    </>}
  </div>;
}

function RadiusEditor({
  area,
  disabled,
  send,
}: {
  area: NonNullable<ReturnType<typeof trainingArea>>;
  disabled: boolean;
  send: (radius: number) => void;
}) {
  const t = useCopy(gameplayCopy);
  const locale = useLocale();
  const [draft, setDraft] = useState(String(area.radius));
  const value = Number(draft);
  return (
    <form
      onSubmit={(event) => {
        event.preventDefault();
        if (
          !disabled &&
          Number.isFinite(value) &&
          value > 0 &&
          value !== area.radius
        )
          send(value);
      }}
    >
      <label>
        {t("trainingRadius")}{" "}
        <input
          type="number"
          step="any"
          required
          value={draft}
          onChange={(e) => setDraft(e.target.value)}
        />
      </label>
      <Button
        type="submit"
        variant="outline"
        disabled={
          disabled ||
          !Number.isFinite(value) ||
          value <= 0 ||
          value === area.radius
        }
      >
        {t("applyRadius")}
      </Button>
      <p>
        {t("radiusReport", { name: area.camp || profileLabel(area.profile, locale), radius: area.radius.toLocaleString(locale) })}
      </p>
    </form>
  );
}
export function Gameplay({
  id,
  csrf,
  canWrite,
  canOperate = canWrite,
  canUseItems = canWrite,
  character,
  variant,
  ownerActions,
}: {
  id: string;
  csrf: string;
  canWrite: boolean;
  canOperate?: boolean;
  canUseItems?: boolean;
  character: Character;
  variant: "compact" | "overview" | "training" | "players" | "party" | "trade" | "profile";
  ownerActions?: { unlocked: boolean };
}) {
  const t = useCopy(gameplayCopy);
  const locale = useLocale();
  const compact = variant === "compact";
  const overview = variant === "overview";
  const training = variant === "training";
  const players = variant === "players";
  const party = variant === "party";
  const trade = variant === "trade";
  const profile = variant === "profile";
  const recentOnly = compact || overview || party || trade || profile;
  const profileChoices = Array.isArray(character.available_profiles)
    && character.available_profiles.some((name) => typeof name === "string" && name !== character.profile);
  const queries = useQueryClient();
  const area = trainingArea(character);
  const [confirm, setConfirm] = useState<"return_to_town" | "disconnect" | null>(null);
  const [lastSent, setLastSent] = useState<string | null>(null);
  const [nativeAttempt, setNativeAttempt] = useState<{
    action: NativeTransitionAction | TradeAction | "reverse_return";
    parameters?: ReverseParameters | TransitionParameters | TradeParameters;
    request_id: string;
  } | null>(null);
  const path = `/api/characters/${encodeURIComponent(id)}/commands`;
  const key = ["commands", id];
  const observeReceipts = !recentOnly || lastSent !== null;
  const streaming = useLiveView({ topic: "commands", character: Number(id), receipt: null }, key, observeReceipts);
  const history = useQuery({
    meta: { characterAccess: true },
    queryKey: key,
    enabled: observeReceipts,
    queryFn: ({ signal }) => api<{ commands: Command[] }>(path, { signal }),
    refetchInterval: (query) =>
      streaming ? false : query.state.data?.commands.some((c) =>
        ["queued", "dispatched"].includes(c.status),
      )
        ? 1500
        : 15000,
    refetchOnWindowFocus: !streaming,
  });
  const submit = useMutation({
    mutationFn: ({
      action,
      request_id,
      parameters,
    }: {
      action: string;
      request_id: string;
      parameters?: { expected: NonNullable<typeof area>; radius: number }
        | NativeChoiceParameters | ReverseParameters | TransitionParameters | TradeParameters;
    }) => post<{ id: string }>(path, csrf, { action, request_id, parameters }),
    onSuccess: (result, request) => {
      setNativeAttempt((attempt) => attempt?.request_id === request.request_id ? null : attempt);
      setLastSent(result.id);
      return queries.invalidateQueries({ queryKey: key });
    },
  });
  const actions = botActions.filter((action) => {
    if (!available(action, character)) return false;
    if (!compact || action === "return_to_town") return true;
    return (
      (action === "start_bot" && character.botting === false) ||
      (action === "stop_bot" && character.botting === true)
    );
  });
  const receipts = history.data?.commands.filter(
    (cmd) => !recentOnly || cmd.id === lastSent,
  );
  function select(action: NativeSelection, parameters: NativeChoiceParameters) {
    submit.mutate({ action, request_id: crypto.randomUUID(), parameters });
  }
  function queueNative(action: NativeTransitionAction | TradeAction | "reverse_return",
    parameters?: ReverseParameters | TransitionParameters | TradeParameters) {
    const retry = nativeAttempt?.action === action && JSON.stringify(nativeAttempt.parameters) === JSON.stringify(parameters);
    const request = retry && nativeAttempt ? nativeAttempt : { action, parameters, request_id: crypto.randomUUID() };
    setNativeAttempt(request);
    submit.mutate(request);
  }
  return (
    <section
      className={compact ? "map-bot-controls" : overview || party || trade ? "stack" : "panel"}
      aria-label={t(profile ? "activeProfile" : trade ? "autoTrade" : players ? "tracking" : "controls")}
    >
      {!recentOnly && <h2>{t(players ? "players" : "controls")}</h2>}
      {!players && !party && !trade && !profile && (canOperate || ownerActions) && (
        <div className={overview ? "overview-controls-grid" : "actions"}>
          {canOperate && actions.map((action) => (
            <Button
              key={action}
              variant={action === "start_bot" ? "default" : action === "stop_bot" ? "destructive" : "outline"}
              disabled={!character.online || submit.isPending}
              onClick={() =>
                (action === "return_to_town" || action === "disconnect")
                  ? setConfirm(action)
                  : submit.mutate({ action, request_id: crypto.randomUUID() })
              }
            >
              {commandActionLabel(action, locale)}
            </Button>
          ))}
          {compact && ownerActions && <CharacterHeaderMore character={character}
            canDisconnect={canOperate && character.online && available("disconnect", character) && !submit.isPending}
            canRemove={ownerActions.unlocked && !submit.isPending} onReview={setConfirm} />}
        </div>
      )}
      {canOperate && confirm && available(confirm, character) && (
        <div className="actions">
          <span>{confirm === "disconnect" && compact
            ? t("disconnectNamed", { name: character.name, server: character.server })
            : travelDescription(confirm, 1, locale)}</span>
          <Button
            disabled={!character.online || submit.isPending}
            onClick={() => {
              submit.mutate({
                action: confirm,
                request_id: crypto.randomUUID(),
              });
              setConfirm(null);
            }}
          >
            {t(confirm === "return_to_town" ? "confirmReturn" : "confirmDisconnect")}
          </Button>
          <Button variant="outline" onClick={() => setConfirm(null)}>
            {t("cancel")}
          </Button>
        </div>
      )}
      {training && canWrite && character.radius_controls === true && area && (
        <RadiusEditor
          key={JSON.stringify(area)}
          area={area}
          disabled={!character.online || submit.isPending}
          send={(radius) =>
            submit.mutate({
              action: "set_training_radius",
              request_id: crypto.randomUUID(),
              parameters: { expected: area, radius },
            })
          }
        />
      )}
      {training &&
        (["set_profile", "set_training_area"] as const).filter((action) => action === "set_profile" ? canOperate : canWrite).map((action) => (
          <NativeSelectionCommand
            key={action}
            action={action}
            members={[character]}
            disabled={!csrf || submit.isPending}
            send={([change]) => {
              if (change) select(action, change.parameters);
            }}
          />
        ))}
      {profile && <>
        <h2>{t("activeProfile")}</h2>
        <p>{typeof character.profile === "string" ? profileLabel(character.profile, locale) : t("profileUnavailable")}</p>
        {canWrite && (profileChoices ? (
          <NativeSelectionCommand action="set_profile" members={[character]}
            disabled={!csrf || submit.isPending || !character.online}
            send={([change]) => { if (change) select("set_profile", change.parameters); }} />
        ) : <p>{t("noProfiles")}</p>)}
      </>}
      {overview && canUseItems && <NativeTransitionControls members={[character]} actions={["job_suit_on", "job_suit_off"]}
        disabled={!csrf || submit.isPending}
        send={(action, [change]) => { if (change) queueNative(action, change.parameters); }} />}
      {overview && canOperate && (
        <>
          <NativeSelectionCommand action="set_profile" members={[character]}
            disabled={!csrf || submit.isPending}
            send={([change]) => { if (change) select("set_profile", change.parameters); }} />
          <NativeSelectionCommand action="start_trace" members={[character]}
            disabled={!csrf || submit.isPending}
            send={([change]) => { if (change) select("start_trace", change.parameters); }} />
          <ReverseCommand members={[character]} disabled={!csrf || submit.isPending}
            send={([change]) => { if (change) queueNative("reverse_return", change.parameters); }} />
        </>
      )}
      {party && canWrite && <NativeTransitionControls members={[character]} actions={["leave_party"]}
        disabled={!csrf || submit.isPending}
        send={(action, [change]) => { if (change) queueNative(action, change.parameters); }} />}
      {trade && canWrite && <TradeControls key={JSON.stringify([character.profile, character.trading, character.trade_loop?.revision])} character={character}
        disabled={!csrf || !character.online || submit.isPending} send={queueNative} />}
      {players && (typeof character.tracing === "boolean" ||
        Array.isArray(character.trace_targets) || character.stop_trace_controls === true) && (
        <section aria-label={t("players")}>
          {character.online && typeof character.tracing === "boolean" && (
            <p>{t(character.tracing ? "tracing" : "traceInactive")}</p>
          )}
          {Array.isArray(character.trace_targets) && (
            <p>
              {t(character.trace_targets_source === "party" ? "partyInRange" : "playersInRange", {
                names: character.online && character.trace_targets.length
                  ? new Intl.ListFormat(locale).format(character.trace_targets) : "—",
              })}
            </p>
          )}
          {canWrite && (
            <div className="actions">
              <NativeSelectionCommand
                action="start_trace"
                members={[character]}
                disabled={!csrf || submit.isPending}
                send={([change]) => {
                  if (change) select("start_trace", change.parameters);
                }}
              />
              {character.stop_trace_controls === true && (
                <Button
                  variant="outline"
                  disabled={!csrf || !character.online || submit.isPending}
                  onClick={() => submit.mutate({
                    action: "stop_trace", request_id: crypto.randomUUID(),
                  })}
                >
                  {commandActionLabel("stop_trace", locale)}
                </Button>
              )}
            </div>
          )}
        </section>
      )}
      {players && !Array.isArray(character.trace_targets) && (
        <p>{t("noNearby")}</p>
      )}
      {submit.error && <p role="alert"><RequestErrorText error={submit.error} /></p>}
      {history.error && <p role="alert"><RequestErrorText error={history.error} /></p>}
      {receipts?.length ? (
        <ul aria-label={t("recent")}>
          {receipts.map((cmd) => (
            <li key={cmd.id}>
              {commandLabel(cmd, locale)}{" "}
              · {commandReceiptStatus(cmd.action, cmd.status, locale, cmd.arrival_observed)} ·{" "}
              {new Date(cmd.created * 1000).toLocaleTimeString(locale)}
            </li>
          ))}
        </ul>
      ) : (
        !recentOnly && history.isSuccess && <p>{t("noRecent")}</p>
      )}
    </section>
  );
}
