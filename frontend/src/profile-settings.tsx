import { Fragment, useEffect, useId, useState, type Dispatch, type ReactNode, type SetStateAction } from "react";
import { skipToken, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { readableQueryData, ApiError, api, post, type Character, type Session } from "./lib/api";
import { characterPanels } from "./lib/character-panels";
import { useReportedRevision } from "./lib/reported-revision";
import { useCommandReceipt } from "./lib/command-receipt";
import { commandStatusCopy } from "./lib/console-copy";
import { useLiveView, type ProfileSettingsPanel as Panel } from "./lib/live-views";
import { copyFor, useCopy, useLocale, type Locale, type Translation } from "./lib/locale";
import { profileEditorCopy } from "./lib/profile-editor-copy";
import { changeProfileSettingsDraft, discardProfileSettingsDraft, emptyProfileSettingsDraft, partyBuffDraftChanges, partyBuffDraftView, profileReviewState,
  sameSetting, type Draft, type PartyBuffAssignments, type ProfileSettingsDraft, type Setting } from "./lib/profile-settings-draft";
import { profileFieldLabel } from "./lib/profile-field-copy";
import { nativeNameMatcher, type NativeSearchLocale } from "./lib/native-labels";
import { allowsSkill, unavailableSkillAdditions, type SkillGroup, type SkillOption } from "./lib/skill-choices";
import { useCharacterTab } from "./lib/use-character-tab";
import { useSession } from "./lib/session";
import { MatchingPasswordEditor } from "./matching-password";
import { profileLabel } from "./native-selection";
import { useSocial } from "./social";
import { RequestErrorText } from "./request-error-text";

type PartyBuffRank = { id: number; name: string; level: number | null };

const panelTitles = {
  attack: characterPanels.attack, protection: characterPanels.protection, town: characterPanels.town, party: characterPanels.party,
  pick_filter: characterPanels["pick-filter"], training: profileEditorCopy.training, trace: profileEditorCopy.trace,
  auto_configure: characterPanels["auto-configure"], bot_notifications: profileEditorCopy.botNotifications,
  pet: characterPanels.pet, quest_options: characterPanels.quest, trade_options: characterPanels.trade,
  stall_options: characterPanels.stall, exchange: ["Exchange", "Takas", "Tausch", "Intercambio", "Troca"],
  academy: characterPanels.academy, guild: characterPanels.guild,
} satisfies Record<Panel, Translation>;

type Choice = { value: string; label: string; read_only?: boolean; skill_level?: number };

type Field = {
  section: string;
  group?: string;
  key: string;
  label: string;
  unit: "toggle" | "percent" | "ms" | "count" | "minutes" | "seconds" | "clock" | "integer_percent" | "distance"
    | "ordered_names" | "invite_rules" | "player_names" | "skill_names" | "player_name" | "choice" | "skill_name" | "text" | "level"
    | "party_buffs";
  skill_group?: SkillGroup;
  max?: number;
  whole_number?: boolean;
  bulk_toggle?: boolean;
  choices?: Choice[];
  choices_available?: boolean;
};
export type SavedTrainingArea = {
  name: string;
  enabled: boolean;
  region: number | null;
  x: number | null;
  y: number | null;
  z: number | null;
  radius: number | null;
  pick_radius: number | null;
  has_script: boolean | null;
  radius_based?: boolean;
  management?: { linked_conditions: number; unresolved_reference: boolean };
};
export type SavedTrainingCondition =
  { kind: "level"; area: string; level: number } | { kind: "unsupported" };
export type TrainingConditionType = { kind: "level"; min: number; max: number; default: number };
export type FlowerPosition = { region: number; x: number; y: number };
export type FlowerSlot = { enabled: boolean; item: string | null; position: FlowerPosition | null };
export type SavedTrainingFlowers = { enabled: boolean | null; slots: (FlowerSlot | null)[] | null };
type LureScript = {
  assigned: boolean;
  revision: string | null;
  local_scripts: { id: string; label: string }[] | null;
};
export type ConditionDraftPredicate =
  | { kind: "weekday"; day: number }
  | { kind: "time"; clock: string; comparison: "at_or_after" | "at_or_before" }
  | { kind: "item_count"; item: string; count: number }
  | { kind: "not_botting" | "not_tracing" | "job_suit_not_equipped" };
export type ConditionDraftAction =
  | { kind: "script"; script_id: string }
  | { kind: "local_python"; function_id: string }
  | { kind: "disable_all" };
export type ConditionDraft = { predicates: ConditionDraftPredicate[]; actions: ConditionDraftAction[] };
export type StandalonePredicate = ConditionDraftPredicate
  | { kind: "unsupported" };
type StandaloneAction = "script" | "local_python" | "disable_all" | "unsupported";
export type StandaloneRule = { enabled: boolean | null; predicates: StandalonePredicate[]; actions: StandaloneAction[] };
type ConditionLocalChoice = { id: string; label: string };
export type StandaloneBuilder = {
  scripts: ConditionLocalChoice[];
  functions?: ConditionLocalChoice[];
  job_suit_predicate?: boolean;
  item_count?: { suggestions: string[] | null };
  editable_rules: (ConditionDraft | null)[];
};
type Profile = {
  profile: string | null;
  at: number | null;
  values: Record<string, Setting> | null;
  revision: string | null;
  matching_password_revision?: string | null;
  fields: Field[];
  skill_options?: SkillOption[];
  skill_options_available?: boolean;
  skill_groups_available?: boolean;
  search_locale?: NativeSearchLocale;
  party_buff_ranks?: Record<string, PartyBuffRank[]> | null;
  areas?: SavedTrainingArea[] | null;
  area_revision?: string | null;
  local_scripts?: { id: string; label: string }[] | null;
  saved_area_scripts?: { id: string; label: string; assignment?: { kind: "inline" } | { kind: "local"; id: string } }[] | null;
  conditions?: SavedTrainingCondition[] | null;
  condition_revision?: string | null;
  condition_types?: TrainingConditionType[];
  standalone?: { revision: string | null; rules: StandaloneRule[]; builder?: StandaloneBuilder };
  flowers?: SavedTrainingFlowers | null;
  flower_revision?: string | null;
  flower_choices?: { value: string; label: string }[];
  flower_choice_source?: "native" | "legacy" | "unavailable" | null;
  lure_script?: LureScript | null;
};
export type ProfileUpdate = {
  action: `set_${Panel}`;
  request_id: string;
  parameters: { profile: string; expected_revision: string; changes: Record<string, Setting> };
};

function unitLabel(unit: Field["unit"], locale: Locale) {
  if (unit === "percent" || unit === "integer_percent") return "%";
  if (unit === "ms") return "ms";
  if (unit === "minutes" || unit === "seconds" || unit === "distance") return copyFor(profileEditorCopy, locale)(unit);
  return "";
}
const exactPlayerName = /^[A-Za-z0-9_]{1,64}$/;
const clockTime = /^(?:[01][0-9]|2[0-3]):[0-5][0-9]$/;
const matchingLevelKeys = ["party.matchingStartLvl", "party.matchingEndLvl"];
const academyJoinTargets = [
  ["academy.Join By Name", "academy.Matching Player Name"],
  ["academy.Join By Title", "academy.Matching Join Title"],
];
const passwordStatusKeys: Record<string, string> = {
  "party.Require Password": "party.password_status",
  "academy.Matching Require Password": "academy.password_status",
};

function choiceLabel(field: Field, choice: Choice, locale: Locale) {
  if (field.choices_available === undefined) return profileFieldLabel(choice.label, locale);
  const t = copyFor(profileEditorCopy, locale);
  if (choice.value === "") return t("none");
  const name = choice.value.trim();
  if (choice.read_only) return t("savedSkill", { name });
  return choice.skill_level == null ? choice.label
    : t("skillLevel", { name, level: choice.skill_level.toLocaleString(locale) });
}

function displayValue(field: Field, setting: Setting | undefined, locale: Locale) {
  const t = copyFor(profileEditorCopy, locale);
  if (setting === undefined) return t("unavailable");
  if (Array.isArray(setting)) return setting.length ? setting.join(" → ") : t("empty");
  if (typeof setting === "boolean") return t(setting ? "on" : "off");
  if (typeof setting === "string") {
    const choice = field.choices?.find((choice) => choice.value === setting);
    return choice ? choiceLabel(field, choice, locale) : setting || t("empty");
  }
  if (isPartyBuffs(setting)) {
    return Object.entries(setting).map(([skill, names]) => `${skill}: ${names.join(", ") || t("noRecipients")}`).join(" · ");
  }
  return [setting.toLocaleString(locale), unitLabel(field.unit, locale)].filter(Boolean).join(" ");
}

function maximum(field: Field) {
  return field.max ?? (field.unit === "ms" ? 600000 : 100);
}

function minimum(field: Field) {
  return field.unit === "level" ? 1 : 0;
}

function usesChoices(field: Field) {
  return field.unit === "choice" || field.unit === "skill_name";
}

function parseValue(field: Field, raw: Draft): Setting | undefined {
  if (field.unit === "party_buffs") return isPartyBuffs(raw) ? raw : undefined;
  if (field.unit === "ordered_names" || field.unit === "invite_rules" || field.unit === "player_names" || field.unit === "skill_names") {
    return Array.isArray(raw) ? raw : undefined;
  }
  if (field.unit === "toggle") return typeof raw === "boolean" ? raw : undefined;
  if (usesChoices(field)) {
    return typeof raw === "string" && field.choices?.some((choice) => choice.value === raw && !choice.read_only)
      ? raw : undefined;
  }
  if (field.unit === "player_name") {
    return typeof raw === "string" && (raw === "" || exactPlayerName.test(raw)) ? raw : undefined;
  }
  if (field.unit === "text") {
    return typeof raw === "string" && (raw === "" || (raw.trim() && raw.length <= maximum(field) && !/[\p{Cc}\p{Cs}]/u.test(raw)))
      ? raw : undefined;
  }
  if (field.unit === "clock") {
    return typeof raw === "string" && raw.length === 5 && clockTime.test(raw) ? raw : undefined;
  }
  if (typeof raw !== "string" || !raw.trim()) return undefined;
  const value = Number(raw);
  if (Number.isFinite(value) && value >= minimum(field) && value <= maximum(field)
    && (fractional(field) || Number.isInteger(value))) return value;
}

function fractional(field: Field) {
  return !field.whole_number && (field.unit === "percent" || field.unit === "distance");
}

function isPartyBuffs(value: Setting | undefined): value is PartyBuffAssignments {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function isStackedField(field: Field) {
  return field.unit === "ordered_names" || field.unit === "invite_rules"
    || field.unit === "player_names" || field.unit === "party_buffs";
}

function ProfileFieldList({
  fields,
  interactive = false,
  renderValue,
}: {
  fields: Field[];
  interactive?: boolean;
  renderValue: (field: Field, controlId: string) => ReactNode;
}) {
  const locale = useLocale();
  const uid = useId();
  const groups = new Map<string, Field[]>();
  for (const field of fields) {
    const group = field.group ?? "";
    const entries = groups.get(group);
    if (entries) entries.push(field);
    else groups.set(group, [field]);
  }
  const groupList = [...groups].map(([group, entries]) => ({
    group,
    skillFields: entries.filter((field) => field.unit === "skill_names"),
    regularFields: entries.filter((field) => field.unit !== "skill_names"),
  }));
  const cardGroups = groupList.filter((entry) => entry.regularFields.length > 0);
  const multiGroup = cardGroups.length >= 2;

  function renderCard(group: string, regularFields: Field[]) {
    const hasStacked = regularFields.some(isStackedField);
    const compactCount = regularFields.filter((field) => !isStackedField(field)).length;
    const twoColRows = !multiGroup && compactCount >= 6;
    const compactCard = !multiGroup && !hasStacked && compactCount < 6;
    return (
      <div className="settings-group" key={`card:${group}`}>
        {group && <h3 className="card-label settings-group-label">{profileFieldLabel(group, locale)}</h3>}
        <section className={compactCard ? "panel settings-card settings-card-compact" : "panel settings-card"}>
          <div className={twoColRows ? "settings-rows-grid" : "divided-list"}>
            {regularFields.map((field) => {
              const stacked = isStackedField(field);
              const controlId = `${uid}-${field.key}`;
              const rowClass = stacked
                ? "settings-row settings-row-stacked"
                : interactive && field.unit === "toggle"
                  ? "settings-row settings-row-toggle"
                  : "settings-row";
              return (
                <div key={field.key} className={rowClass}>
                  {interactive && !stacked ? (
                    <label className="settings-row-label" htmlFor={controlId}>{profileFieldLabel(field.label, locale)}</label>
                  ) : (
                    <span className="settings-row-label">{profileFieldLabel(field.label, locale)}</span>
                  )}
                  <div className="settings-row-control">{renderValue(field, controlId)}</div>
                </div>
              );
            })}
          </div>
        </section>
      </div>
    );
  }

  return (
    <div className="stack">
      {groupList.map(({ group, skillFields }) =>
        skillFields.length > 0 ? (
          <Fragment key={`skills:${group}`}>
            {group && !cardGroups.some((entry) => entry.group === group) && (
              <h3 className="card-label settings-group-label">{profileFieldLabel(group, locale)}</h3>
            )}
            {skillFields.map((field) => (
              <div key={field.key}>{renderValue(field, `${uid}-${field.key}`)}</div>
            ))}
          </Fragment>
        ) : null,
      )}
      {cardGroups.length > 0 && (
        multiGroup ? (
          <div className="settings-groups-grid">
            {cardGroups.map(({ group, regularFields }) => renderCard(group, regularFields))}
          </div>
        ) : (
          renderCard(cardGroups[0].group, cardGroups[0].regularFields)
        )
      )}
    </div>
  );
}

function OrderedSettings({ field, names, pending, skillOptions, skillGroupsAvailable, searchLocale,
  playerSuggestions, groupSwitcher, onChange }: {
  field: Field; names: string[]; pending: boolean; skillOptions?: SkillOption[];
  skillGroupsAvailable?: boolean; searchLocale?: NativeSearchLocale;
  playerSuggestions?: Map<string, string>; groupSwitcher?: ReactNode; onChange: (names: string[]) => void;
}) {
  const locale = useLocale();
  const t = useCopy(profileEditorCopy);
  const label = profileFieldLabel(field.label, locale);
  const position = (name: string, index: number) => ({ name, position: (index + 1).toLocaleString(locale), field: label });
  const [name, setName] = useState("");
  const [showAll, setShowAll] = useState(false);
  const [search, setSearch] = useState("");
  const skillNames = field.unit === "skill_names";
  const membership = field.unit === "invite_rules" || field.unit === "player_names" || skillNames;
  const group = field.skill_group;
  const allowAll = group !== "resurrect" && group !== "imbue";
  const all = allowAll && showAll;
  const matchesSkill = nativeNameMatcher(search, searchLocale);
  const available = skillNames && group ? (skillOptions ?? []).filter((skill) => !names.includes(skill.name)
    && allowsSkill(skill, group) && (all || skill.groups.includes(group)) && matchesSkill(skill.name)) : [];
  const skillSourceMessage = skillOptions === undefined ? "choicesUnavailable"
    : skillOptions.length > 0 && !all && skillGroupsAvailable === false ? "skillGroupsUnavailable"
      : available.length === 0 ? "noSkills" : null;
  const levelByName = skillNames ? new Map((skillOptions ?? []).map((skill) => [skill.name, skill.level])) : undefined;
  const newEntry = field.unit === "invite_rules" ? `^${name}$` : name;
  const canAdd = !pending && names.length < 48 && !names.includes(newEntry)
    && (skillNames ? available.some((skill) => skill.name === name) : exactPlayerName.test(name));
  function move(index: number, nextIndex: number) {
    const next = [...names];
    [next[index], next[nextIndex]] = [next[nextIndex], next[index]];
    onChange(next);
  }

  if (skillNames) {
    return (
      <div className="skill-picker-split">
        <section className="panel skill-picker-card">
          <div className="row skill-picker-head">
            <h3>{t("skills")}</h3>
            <div className="actions">
              {allowAll && (
                <Button type="button" size="xs" variant={showAll ? "secondary" : "ghost"} aria-pressed={showAll}
                  onClick={() => setShowAll(!showAll)}>
                  {t("allSkills")}
                </Button>
              )}
              <input
                type="search"
                className="skill-picker-search"
                aria-label={t("filterSkills", { field: label })}
                placeholder={t("filter")}
                value={search}
                onChange={(event) => setSearch(event.target.value)}
              />
            </div>
          </div>
          {skillSourceMessage && <p className="muted" role="status">{t(skillSourceMessage)}</p>}
          {available.length > 0 && (
            <ul className="divided-list skill-picker-list" aria-label={t("availableSkills", { field: label })}>
              {available.map((skill) => (
                <li key={skill.name} className="row skill-picker-row">
                  <span className="skill-picker-name">{skill.name}</span>
                  <div className="actions">
                    {skill.level != null && <small className="muted">{t("level", { level: skill.level.toLocaleString(locale) })}</small>}
                    <Button
                      type="button"
                      size="xs"
                      variant="outline"
                      aria-label={t("addSkill", { name: skill.name, field: label })}
                      disabled={pending || names.length >= 48}
                      onClick={() => onChange([...names, skill.name])}
                    >
                      {t("add")}
                    </Button>
                  </div>
                </li>
              ))}
            </ul>
          )}
        </section>
        <section className="panel skill-picker-card">
          <div className="row skill-picker-head">
            <h3>{t("inOrder")}</h3>
            {groupSwitcher ?? <span className="badge">{label} ({names.length.toLocaleString(locale)})</span>}
          </div>
          {names.length === 0 ? (
            <p className="muted">{t("noOrderedSkills")}</p>
          ) : (
            <ol className="divided-list skill-picker-list" aria-label={label}>
              {names.map((entry, index) => {
                const level = levelByName?.get(entry);
                return (
                  <li key={`${entry}:${index}`} className="row skill-picker-row">
                    <div className="actions">
                      <span className="skill-order-index">{(index + 1).toLocaleString(locale)}</span>
                      <span className="skill-picker-name">{entry}</span>
                    </div>
                    <div className="actions">
                      {level != null && <small className="muted">{t("level", { level: level.toLocaleString(locale) })}</small>}
                      <Button type="button" size="icon-xs" variant="ghost" disabled={pending || index === 0}
                        aria-label={t("moveUp", position(entry, index))}
                        onClick={() => move(index, index - 1)}>↑</Button>
                      <Button type="button" size="icon-xs" variant="ghost" disabled={pending || index === names.length - 1}
                        aria-label={t("moveDown", position(entry, index))}
                        onClick={() => move(index, index + 1)}>↓</Button>
                      <Button type="button" size="icon-xs" variant="ghost" disabled={pending}
                        aria-label={t("remove", position(entry, index))}
                        onClick={() => onChange(names.filter((_, position) => position !== index))}>×</Button>
                    </div>
                  </li>
                );
              })}
            </ol>
          )}
        </section>
      </div>
    );
  }

  return <div className="stack">
    {names.length === 0 ? <span className="muted">{t("empty")}</span> : <ol className="divided-list settings-order-list" aria-label={label}>
      {names.map((entry, index) => <li key={index} className="row">
        <span>{(index + 1).toLocaleString(locale)}. {entry}</span>
        <span className="actions">
          <Button type="button" size="icon-xs" variant="outline" disabled={pending || index === 0}
            aria-label={t("moveUp", position(entry, index))}
            onClick={() => move(index, index - 1)}>↑</Button>
          <Button type="button" size="icon-xs" variant="outline" disabled={pending || index === names.length - 1}
            aria-label={t("moveDown", position(entry, index))}
            onClick={() => move(index, index + 1)}>↓</Button>
          {membership && <Button type="button" size="icon-xs" variant="outline" disabled={pending}
            aria-label={t("remove", position(entry, index))}
            onClick={() => onChange(names.filter((_, position) => position !== index))}>×</Button>}
        </span>
      </li>)}
    </ol>}
    {membership && <div className="actions">
      {playerSuggestions && playerSuggestions.size > 0 && <select aria-label={t("observed")}
        value={playerSuggestions.has(name) ? name : ""} disabled={pending || names.length >= 48}
        onChange={(event) => setName(event.target.value)}>
        <option value="">{t("chooseObserved")}</option>
        {[...playerSuggestions].map(([player, source]) => (
          <option value={player} key={player} disabled={names.includes(player)}>{player} · {source}</option>
        ))}
      </select>}
      <input type="text" aria-label={t("playerField", { field: label })} placeholder={t("player")}
        maxLength={64} value={name} disabled={pending || names.length >= 48}
        aria-invalid={name !== "" && !exactPlayerName.test(name)}
        onChange={(event) => setName(event.target.value)} />
      <Button type="button" size="sm" variant="outline" disabled={!canAdd} onClick={() => {
        onChange([...names, newEntry]);
        setName("");
      }}>{t("add")}</Button>
      {field.unit === "invite_rules" && <small className="muted">{t("exact")}</small>}
    </div>}
  </div>;
}

function PartyBuffSettings({ character, buffs, ranks, pending = false, onChange }: {
  character: Character; buffs: PartyBuffAssignments; ranks?: Profile["party_buff_ranks"];
  pending?: boolean; onChange?: (skill: string, names: string[]) => void;
}) {
  const locale = useLocale();
  const t = useCopy(profileEditorCopy);
  const [showAll, setShowAll] = useState(false);
  const [selected, setSelected] = useState<string>();
  const social = useSocial(String(character.id), onChange !== undefined);
  const observations = social.data?.fresh ? social.data.observations : undefined;
  const suggestions = new Map<string, string>();
  for (const player of observations?.players?.rows ?? []) {
    if (exactPlayerName.test(player.name)) {
      suggestions.set(player.name, observations?.players?.source === "nearby" ? t("nearby") : t("party"));
    }
  }
  for (const player of observations?.party ?? []) {
    if (exactPlayerName.test(player.name)) suggestions.set(player.name, t("party"));
  }
  if (!suggestions.has(character.name) && exactPlayerName.test(character.name)) {
    suggestions.set(character.name, t("thisCharacter"));
  }
  const all = Object.keys(buffs).sort((left, right) => left.localeCompare(right));
  const learned = (key: string) => ranks && Object.hasOwn(ranks, key) ? ranks[key] : [];
  const visible = showAll ? all : all.filter((key) => learned(key).length || buffs[key].length);
  const skill = selected && visible.includes(selected) ? selected : visible[0];
  if (all.length === 0) return <p>{t("noBuffRows")}</p>;
  return <div className="stack">
    <div className="actions">
      <Button type="button" size="sm" variant="outline" aria-pressed={showAll} onClick={() => setShowAll(!showAll)}>
        {showAll ? t("learnedAssigned") : t("showAll", { count: all.length.toLocaleString(locale) })}
      </Button>
      {skill && <select aria-label={t("buffSkill")} value={skill} onChange={(event) => setSelected(event.target.value)}>
        {visible.map((key) => <option key={key} value={key}>{key} · {t(buffs[key].length === 1 ? "oneRecipient" : "recipientCount", { count: buffs[key].length.toLocaleString(locale) })}</option>)}
      </select>}
    </div>
    {!skill ? <p>{t(ranks == null ? "learnedBuffsUnavailable" : "noBuffs")}</p> : <>
      {learned(skill).length > 0 ? <p className="muted">
        {learned(skill).map(({ name, level }) => level == null ? name.trim() : t("skillLevel", { name: name.trim(), level: level.toLocaleString(locale) })).join(" · ")}
      </p> : <p className="muted">{t(ranks == null ? "ranksUnavailable" : "noRank")}</p>}
      {onChange ? <>
        <OrderedSettings key={skill} field={{ section: "Party", key: skill, label: t("skillRecipients", { name: skill }), unit: "player_names" }}
          names={buffs[skill]} pending={pending} playerSuggestions={suggestions}
          onChange={(names) => onChange(skill, names)} />
        {observations?.party == null && <small>{t("partyUnavailable")}</small>}
        {observations?.players?.source !== "nearby" && <small>{t("nearbyUnavailable")}</small>}
      </> : <p>{buffs[skill].join(", ") || t("noRecipients")}</p>}
    </>}
  </div>;
}

function SettingsEditor({ data, section, character, profile, revision, pending, panel, workspace, setWorkspace, onSave }: {
  data: Profile; section: string; character: Character; profile: string; revision: string; pending: boolean;
  panel: Panel; workspace: ProfileSettingsDraft; setWorkspace: Dispatch<SetStateAction<ProfileSettingsDraft>>;
  onSave: (changes: Record<string, Setting>) => void;
}) {
  const locale = useLocale();
  const t = useCopy(profileEditorCopy);
  const title = useCopy(panelTitles)(panel);
  const reviewTitle = t("review", { panel: title });
  const { values: draft, selectedSkillList } = workspace;
  const reviewState = profileReviewState(workspace, revision);
  const review = reviewState === "current";
  const fields = data.fields.filter((field) => field.section === section);
  const skillLists = fields.filter((field) => field.skill_group === "attack" || field.skill_group === "buff");
  const skillList = skillLists.find((field) => field.key === selectedSkillList)?.key ?? skillLists[0]?.key;
  const sectionFields = fields.filter((field) => !skillLists.includes(field) || field.key === skillList);
  const bulkFields = sectionFields.filter((field) => field.bulk_toggle && typeof data.values?.[field.key] === "boolean");
  const edits = data.fields.flatMap<{ field: Field; previous: Setting; next: Setting | undefined }>((field) => {
    const raw = draft[field.key];
    const previous = data.values?.[field.key];
    if (raw === undefined || previous === undefined) return [];
    const next = parseValue(field, raw);
    if (isPartyBuffs(previous) && isPartyBuffs(next)) {
      const changed = Object.entries(partyBuffDraftChanges(previous, next));
      if (!changed.length) return [];
      return [{
        field,
        previous: Object.fromEntries(changed.map(([key]) => [key, previous[key]])),
        next: Object.fromEntries(changed),
      }];
    }
    return sameSetting(next, previous) ? [] : [{ field, previous, next }];
  });
  const unavailableEdit = Object.entries(draft).some(([key, raw]) => {
    const saved = data.values?.[key];
    return saved === undefined || !data.fields.some((field) => field.key === key)
      || (isPartyBuffs(raw) && (!isPartyBuffs(saved) || Object.keys(raw).some((skill) => !Object.hasOwn(saved, skill))));
  });
  const invalid = edits.some(({ next }) => next === undefined);
  const skillOptions = data.skill_options_available === false ? undefined : data.skill_options;
  const missingSkills = [...new Set(edits.flatMap(({ field, previous, next }) =>
    field.unit === "skill_names" && field.skill_group && Array.isArray(previous) && Array.isArray(next)
      ? unavailableSkillAdditions(previous, next, field.skill_group, skillOptions ?? []) : []))];
  const desired = (key: string) => edits.find(({ field }) => field.key === key)?.next ?? data.values?.[key];
  const [lower, upper] = matchingLevelKeys.map(desired);
  const invalidMatchingLevels = panel === "party" && edits.some(({ field }) => matchingLevelKeys.includes(field.key))
    && (typeof lower !== "number" || typeof upper !== "number" || lower > upper);
  const invalidAcademyTarget = panel === "academy" && academyJoinTargets.some(([enable, target]) => (
    edits.some(({ field }) => field.key === enable || field.key === target)
    && desired(enable) === true && !String(desired(target) ?? "").trim()
  ));
  const ready = !pending && edits.length > 0 && !unavailableEdit && !invalid && !invalidMatchingLevels && !invalidAcademyTarget
    && missingSkills.length === 0;
  function change(key: string, raw: Draft) {
    const field = data.fields.find((candidate) => candidate.key === key);
    const saved = data.values?.[key];
    const unchanged = !!field && saved !== undefined && sameSetting(parseValue(field, raw), saved);
    setWorkspace((previous) => changeProfileSettingsDraft(previous, { [key]: unchanged ? undefined : raw }));
  }
  function changePartyBuff(key: string, saved: PartyBuffAssignments, skill: string, names: string[]) {
    setWorkspace((previous) => {
      const input = previous.values[key];
      const changes = { ...(isPartyBuffs(input) ? input : {}), [skill]: names };
      if (sameSetting(saved[skill], names)) delete changes[skill];
      return changeProfileSettingsDraft(previous, { [key]: Object.keys(changes).length > 0 ? changes : undefined });
    });
  }
  function toggleBulk(enabled: boolean) {
    const changes = Object.fromEntries(bulkFields.map((field) => [
      field.key, data.values?.[field.key] === enabled ? undefined : enabled,
    ]));
    setWorkspace((previous) => changeProfileSettingsDraft(previous, changes));
  }
  function save() {
    if (!ready || !review) return;
    const changes: Record<string, Setting> = {};
    for (const { field, next } of edits) {
      if (next === undefined) return;
      changes[field.key] = next;
    }
    onSave(changes);
  }
  const skillGroupSwitcher = skillLists.length > 1 ? (
    <select aria-label={t("skillGroup")} value={skillList} onChange={(event) => {
      const selectedSkillList = event.target.value;
      setWorkspace((previous) => ({ ...previous, selectedSkillList, reviewRevision: null }));
    }}>
      {skillLists.map((field) => {
        const listVal = draft[field.key] ?? data.values?.[field.key];
        const count = Array.isArray(listVal) ? listVal.length : 0;
        return <option key={field.key} value={field.key}>{profileFieldLabel(field.label, locale)} ({count.toLocaleString(locale)})</option>;
      })}
    </select>
  ) : undefined;
  return <div className="stack">
    {bulkFields.length > 0 && <div className="actions" role="group" aria-label={t("bulkChoices", { section: profileFieldLabel(section, locale) })}>
      {[true, false].map((enabled) => <Button key={String(enabled)} type="button" size="sm" variant="outline"
        disabled={pending || bulkFields.every((field) => (draft[field.key] ?? data.values?.[field.key]) === enabled)}
        onClick={() => toggleBulk(enabled)}>{t(enabled ? "enableAll" : "disableAll")}</Button>)}
    </div>}
    <ProfileFieldList fields={sectionFields} interactive renderValue={(field, controlId) => {
      const previous = data.values?.[field.key];
      const raw = draft[field.key];
      const unit = unitLabel(field.unit, locale);
      const label = profileFieldLabel(field.label, locale);
      const readOnly = usesChoices(field) && !field.choices?.some((choice) => !choice.read_only);
      const passwordStatus = passwordStatusKeys[field.key];
      const needsPassword = passwordStatus !== undefined && previous === false
        && data.values?.[passwordStatus] !== "configured";
      const inactiveMinimum = field.key === "stall.Count"
        && (draft["stall.Automatic Stall"] ?? data.values?.["stall.Automatic Stall"]) !== true;
      if (isPartyBuffs(previous)) {
        return <PartyBuffSettings character={character} buffs={isPartyBuffs(raw) ? partyBuffDraftView(previous, raw) : previous}
          ranks={data.party_buff_ranks} pending={pending} onChange={(skill, names) => changePartyBuff(field.key, previous, skill, names)} />;
      }
      return previous === undefined || readOnly ? displayValue(field, previous, locale) : Array.isArray(previous) ? (
        <OrderedSettings field={field} names={Array.isArray(raw) ? raw : previous} pending={pending} skillOptions={skillOptions}
          skillGroupsAvailable={data.skill_groups_available} searchLocale={data.search_locale}
          groupSwitcher={field.unit === "skill_names" ? skillGroupSwitcher : undefined}
          onChange={(names) => change(field.key, names)} />
      ) : typeof previous === "boolean" ? (
        <input id={controlId} type="checkbox" aria-label={label} checked={(raw ?? previous) === true}
          disabled={pending || needsPassword} onChange={(event) => change(field.key, event.target.checked)} />
      ) : usesChoices(field) ? (
        <div className="stack">
          <select id={controlId} aria-label={label} value={typeof raw === "string" ? raw : String(previous)}
            aria-invalid={raw !== undefined && parseValue(field, raw) === undefined}
            disabled={pending} onChange={(event) => change(field.key, event.target.value)}>
            {field.choices?.map((choice) => (
              <option key={choice.value} value={choice.value} disabled={choice.read_only}>{choiceLabel(field, choice, locale)}</option>
            ))}
          </select>
          {field.choices_available === false && <small className="muted">{t("choicesUnavailable")}</small>}
          {field.choices_available === true && !field.choices?.some((choice) => choice.value && !choice.read_only)
            && <small className="muted">{t("noSkills")}</small>}
        </div>
      ) : field.unit === "player_name" || field.unit === "text" ? (
        <input id={controlId} type="text" aria-label={label} value={typeof raw === "string" ? raw : String(previous)}
          maxLength={field.unit === "player_name" ? 64 : maximum(field)} disabled={pending}
          aria-invalid={raw !== undefined && parseValue(field, raw) === undefined}
          onChange={(event) => change(field.key, event.target.value)} />
      ) : field.unit === "clock" ? (
        <input id={controlId} type="time" aria-label={label} step={60} value={typeof raw === "string" ? raw : String(previous)}
          disabled={pending} aria-invalid={raw !== undefined && parseValue(field, raw) === undefined}
          onChange={(event) => change(field.key, event.target.value)} />
      ) : (
        <span className="protection-value">
          <input id={controlId} type="number" aria-label={unit ? `${label} (${unit})` : label}
            min={minimum(field)} max={maximum(field)} step={fractional(field) ? "any" : "1"}
            aria-invalid={raw !== undefined && parseValue(field, raw) === undefined}
            value={typeof raw === "string" ? raw : previous} disabled={pending || inactiveMinimum}
            onChange={(event) => change(field.key, event.target.value)} />
          {unit && <span className="muted">{unit}</span>}
        </span>
      );
    }} />
    {unavailableEdit && <p role="status">{t("draftSettingUnavailable")}</p>}
    {reviewState === "changed" && edits.length > 0 && <p role="status">{t("savedSettingsChanged")}</p>}
    {invalid && <p role="alert">{t("invalid")}</p>}
    {invalidMatchingLevels && <p role="alert">{t("invalidLevels")}</p>}
    {invalidAcademyTarget && <p role="alert">{t("invalidAcademy")}</p>}
    {missingSkills.length > 0 && <p role="status">{t("unavailableSkillAdditions", {
      names: new Intl.ListFormat(locale).format(missingSkills),
    })}</p>}
    {review && <section className="panel stack" aria-label={reviewTitle}>
      <h3>{reviewTitle}</h3>
      <p>{t("saveAndReload", { name: character.name, server: character.server, profile: profileLabel(profile, locale) })}</p>
      <ul className="divided-list">{edits.map(({ field, previous, next }) => <li key={field.key}>
        <strong>{profileFieldLabel(field.section, locale)} · {profileFieldLabel(field.label, locale)}</strong>: {displayValue(field, previous, locale)} → {displayValue(field, next, locale)}
      </li>)}</ul>
    </section>}
    {(edits.length > 0 || Object.keys(draft).length > 0) && <div className="actions">
      {review ? <>
        <Button disabled={!ready} onClick={save}>{t("confirm")}</Button>
        <Button variant="outline" disabled={pending} onClick={() => setWorkspace((previous) => ({ ...previous, reviewRevision: null }))}>
          {t("cancelReview")}
        </Button>
      </> : edits.length > 0 && <Button disabled={!ready}
        onClick={() => setWorkspace((previous) => ({ ...previous, reviewRevision: revision }))}>
        {t("reviewCount", { count: edits.length.toLocaleString(locale) })}
      </Button>}
      <Button variant="outline" disabled={pending} onClick={() => setWorkspace(discardProfileSettingsDraft)}>{t("discard")}</Button>
    </div>}
  </div>;
}

export function reportedSettingsRevision(panel: Panel, character: Character) {
  const value = character[`${panel}_edit_revision`];
  return typeof value === "string" ? value : null;
}

export function useSavedProfileSettings(id: string, character: Character, panel: Panel, observe = true) {
  const cacheScope = useSession(false).data?.cache_scope;
  const enabled = observe && !!cacheScope;
  const queryKey = [panel, id, character.profile, cacheScope];
  const revisions = [reportedSettingsRevision(panel, character),
    panel === "training" ? character.training_area_edit_revision : null,
    panel === "training" ? character.saved_training_script_revision : null,
    panel === "training" ? character.training_conditions_edit_revision : null,
    panel === "training" ? character.standalone_conditions_revision : null,
    panel === "training" ? character.training_flowers_edit_revision : null,
    panel === "party" || panel === "academy" ? character[`${panel}_password_revision`] : null,
    panel === "attack" ? character.lure_script_revision : null];
  const live = useLiveView({ topic: "profile_settings", character: Number(id), panel }, queryKey, enabled);
  const query = useQuery({
    meta: { characterAccess: true },
    queryKey,
    queryFn: cacheScope
      ? ({ signal }) => api<Profile>(`/api/characters/${encodeURIComponent(id)}/${panel}`, { signal, cacheScope })
      : skipToken,
    enabled,
    refetchInterval: enabled && !live ? 15000 : false,
    refetchOnWindowFocus: !live,
  });
  useReportedRevision(queryKey, revisions, enabled && !live, query.refetch);
  return query;
}

export function useProfileSave<Request = ProfileUpdate>(id: string, csrf: string, canWrite: boolean) {
  const cacheScope = useSession(false).data?.cache_scope;
  type Attempt = { request: Request; scope: string; character: string };
  const [last, setLast] = useState<{ receipt: string; scope: string; character: string } | null>(null);
  const [attempt, setAttempt] = useState<Attempt | null>(null);
  const client = useQueryClient();
  const receipt = last && last.scope === cacheScope && last.character === id ? last.receipt : null;
  const activeAttempt = attempt && attempt.scope === cacheScope && attempt.character === id ? attempt : null;
  const outcome = useCommandReceipt(id, canWrite ? receipt : null);
  const write = useMutation({
    mutationFn: ({ request, scope, character }: Attempt) => post<{ id: string }>(
      `/api/characters/${encodeURIComponent(character)}/commands`, csrf, request, { cacheScope: scope },
    ),
    onSuccess: ({ id: command }, submission) => {
      if (client.getQueryData<Session>(["session"])?.cache_scope !== submission.scope) return;
      setLast({ receipt: command, scope: submission.scope, character: submission.character });
      setAttempt((current) => current === submission ? null : current);
      void client.invalidateQueries({ queryKey: ["commands", submission.character] });
    },
    onError: (error, submission) => {
      if (error instanceof ApiError && error.status < 500) {
        setAttempt((current) => current === submission ? null : current);
      }
    },
  });
  const pending = write.isPending || outcome.waiting;
  const blocked = !canWrite || !csrf || !cacheScope || pending || activeAttempt !== null;
  function submit(request: Request) {
    if (blocked || !cacheScope) return;
    const submission = { request, scope: cacheScope, character: id };
    setAttempt(submission);
    write.mutate(submission);
  }
  return {
    status: outcome.status, receipt, blocked, pending, submit,
    receiptError: outcome.error,
    error: write.error,
    retry: activeAttempt && canWrite && csrf ? () => { if (!pending) write.mutate(activeAttempt); } : null,
  };
}

type SaveFeedback = Pick<ReturnType<typeof useProfileSave>, "status" | "receiptError" | "error" | "retry" | "pending">;

export function ProfileSaveFeedback({ save, label }: { save: SaveFeedback; label: string }) {
  const t = useCopy(profileEditorCopy);
  const status = useCopy(commandStatusCopy);
  return <>
    {save.status && save.status !== "unavailable" && <p role="status">{label} · {Object.hasOwn(commandStatusCopy, save.status)
      ? status(save.status as keyof typeof commandStatusCopy) : t("unknownStatus")}</p>}
    {(save.receiptError || save.status === "unavailable") && <p role="alert">{t("receiptUnavailable")}</p>}
    {save.error && <div className="actions">
      <p role="alert"><RequestErrorText error={save.error} /></p>
      {save.retry && <Button variant="outline" disabled={save.pending} onClick={save.retry}>{t("retry")}</Button>}
    </div>}
  </>;
}

type LureAssignment = {
  profile: string;
  expected_revision: string;
  scope: "lure";
  script_id: null;
  local_script_id?: string;
};

function LureScriptAssignment({ id, character, csrf, canWrite, sample, profile }: {
  id: string; character: Character; csrf: string; canWrite: boolean;
  sample?: LureScript | null; profile: string | null;
}) {
  const locale = useLocale();
  const t = useCopy(profileEditorCopy);
  const [selected, setSelected] = useState("");
  const [review, setReview] = useState<LureAssignment>();
  const client = useQueryClient();
  const save = useProfileSave<{ action: "assign_training_script"; request_id: string; parameters: LureAssignment }>(
    id, csrf, canWrite,
  );
  const revision = sample?.revision;
  const eligible = canWrite && character.online && profile !== null && profile === character.profile
    && !!revision && revision === character.lure_script_revision;
  const scripts = sample?.local_scripts ?? [];
  const choice = scripts.find((script) => script.id === selected);
  const assigned = sample?.assigned === true;
  const clear = assigned && selected === "clear";
  const proposed: LureAssignment | undefined = eligible && (choice || clear) ? {
    profile, scope: "lure", expected_revision: revision, script_id: null, local_script_id: choice?.id,
  } : undefined;
  const confirmed = review && proposed && review.profile === proposed.profile
    && review.expected_revision === proposed.expected_revision && review.local_script_id === proposed.local_script_id
    ? review : undefined;
  useEffect(() => {
    if (save.status === "done") {
      void client.invalidateQueries({ queryKey: ["attack", id] });
      void client.invalidateQueries({ queryKey: ["character", id] });
    }
  }, [client, id, save.status]);
  return <section className="stack" aria-label={t("lureAssignment")}>
    <h3>{t("lureFile")}</h3>
    <p>{t(sample == null ? "lureUnavailable" : sample.assigned ? "lureAssigned" : "lureUnassigned")}</p>
    {eligible && <>
      {scripts.length === 0 && <p>{t("noLureFiles")}</p>}
      {(assigned || scripts.length > 0) && <label>{t("localFile")}{" "}
        <select value={choice || clear ? selected : ""} disabled={save.blocked} onChange={(event) => {
          setSelected(event.target.value);
          setReview(undefined);
        }}>
          <option value="">{t("chooseFile")}</option>
          {assigned && <option value="clear">{t("clearAssignment")}</option>}
          {scripts.map((script) => <option key={script.id} value={script.id}>{script.label}</option>)}
        </select>
      </label>}
      {confirmed && <p>{t(clear ? "clearLure" : "assignLure", {
        file: choice?.label ?? "", name: character.name, profile: profileLabel(confirmed.profile, locale),
      })}</p>}
      {review && !confirmed && <p role="status">{t("changedLure")}</p>}
      {(assigned || scripts.length > 0) && <div className="actions">
        {confirmed ? <>
          <Button type="button" disabled={save.blocked} onClick={() => {
            save.submit({ action: "assign_training_script", request_id: crypto.randomUUID(), parameters: confirmed });
            setReview(undefined);
            setSelected("");
          }}>{t(clear ? "confirmRemoval" : "confirmAssignment")}</Button>
          <Button type="button" variant="outline" onClick={() => setReview(undefined)}>{t("cancelReview")}</Button>
        </> : <Button type="button" disabled={!proposed || save.blocked} onClick={() => setReview(proposed)}>
          {t(clear ? "reviewRemoval" : "reviewAssignment")}
        </Button>}
      </div>}
    </>}
    {canWrite && <ProfileSaveFeedback save={save} label={t("lureChange")} />}
  </section>;
}

export function CharacterProfileTabs(props: {
  id: string; character: Character; csrf: string; canWrite: boolean; panel: "attack" | "protection" | "bot_notifications";
}) {
  const [value, select] = useCharacterTab(props.id, props.panel === "bot_notifications" ? "notifications" : props.panel);
  return <SavedProfileSettings {...props} expanded sectionSelection={{ value, select }} />;
}

type SavedProfileSettingsProps = {
  id: string; character: Character; csrf: string; canWrite: boolean; panel: Panel;
  expanded?: boolean; section?: string; visible?: boolean;
  sectionSelection?: { value: string; select: (name: string) => void };
};

export function SavedProfileSettings(props: SavedProfileSettingsProps) {
  const { id, character, csrf, canWrite, panel } = props;
  const save = useProfileSave(id, csrf, canWrite);
  const profile = typeof character.profile === "string" ? character.profile : null;
  return <SavedProfileSettingsPage key={JSON.stringify([id, panel, profile])} {...props} save={save} />;
}

function SavedProfileSettingsPage({
  id, character, csrf, canWrite, panel, expanded = false, section: externalSection, visible = true, sectionSelection, save,
}: SavedProfileSettingsProps & { save: ReturnType<typeof useProfileSave<ProfileUpdate>> }) {
  const locale = useLocale();
  const t = useCopy(profileEditorCopy);
  const title = useCopy(panelTitles)(panel);
  const savedSettings = t("savedSettings", { panel: title });
  const [open, setOpen] = useState(expanded);
  const [workspace, setWorkspace] = useState(emptyProfileSettingsDraft);
  const [submitted, setSubmitted] = useState<{ revision: string; previousReceipt: string | null }>();
  const [localSection, setSection] = useState({
    attack: "Attack", protection: "Potions", town: "Options", party: "Options", training: "Collision", trace: "Options",
    pick_filter: "Options",
    auto_configure: "Options",
    bot_notifications: "Events", pet: "Attack pet", quest_options: "Options", trade_options: "Options", stall_options: "Options",
    exchange: "Exchange", academy: "Options", guild: "Invitations",
  }[panel]);
  const section = externalSection ?? sectionSelection?.value ?? localSection;
  const observe = visible && (open || externalSection !== undefined);
  const reportedRevision = reportedSettingsRevision(panel, character);
  const query = useSavedProfileSettings(id, character, panel, observe);
  const data = readableQueryData(query);
  const profile = data?.profile;
  const revision = data?.revision;
  const editable = canWrite && character.online && profile != null && profile === character.profile
    && revision != null && revision === reportedRevision;
  const appliedReceipt = submitted && save.status === "done" && submitted.previousReceipt !== save.receipt ? save.receipt : null;
  const awaitingReadback = !!appliedReceipt && revision === submitted?.revision;
  useEffect(() => {
    if (appliedReceipt) setWorkspace(discardProfileSettingsDraft);
  }, [appliedReceipt]);
  const passwordPanel = panel === "party" && section === "Matching" ? panel
    : panel === "academy" && section === "Options" ? panel : null;
  const passwordEditor = visible && canWrite && passwordPanel && <MatchingPasswordEditor key={`${id}:${passwordPanel}`}
    id={id} name={character.name} panel={passwordPanel} profile={profile ?? null} csrf={csrf}
    revision={editable && !query.error ? data?.matching_password_revision ?? null : null}
    configured={data?.values?.[`${passwordPanel}.password_status`] === "configured"}
    required={data?.values?.[passwordPanel === "party" ? "party.Require Password" : "academy.Matching Require Password"] === true}
    busy={save.blocked || !editable || awaitingReadback} />;
  const content = !data && query.error ? <p role="alert"><RequestErrorText error={query.error} /></p> : !data ? (
    <p role="status">{t("loading")}</p>
  ) : <div className="stack">
    {externalSection === undefined && (data.values !== null || data.lure_script != null)
      && <div className="segmented" role="group" aria-label={t("sections", { panel: title })}>
        {[...new Set(data.fields.map((field) => field.section))].map((name) => (
          <Button key={name} type="button" variant="ghost"
            aria-pressed={section === name} onClick={() => (sectionSelection?.select ?? setSection)(name)}>{profileFieldLabel(name, locale)}</Button>
        ))}
    </div>}
    <p className="profile-meta-bar">
      {data.profile === null ? t("profileUnavailable") : t("currentProfile", { profile: profileLabel(data.profile, locale) })}
      {data.at !== null && <> · {t("sampled", { time: new Date(data.at * 1000).toLocaleString(locale) })}</>}
    </p>
    {panel === "attack" && section === "Lure" && <section className="panel">
      <LureScriptAssignment id={id} character={character}
        csrf={csrf} canWrite={canWrite} sample={data.lure_script} profile={data.profile} />
    </section>}
    {data.values === null ? <section className="panel empty"><p>{t("settingsUnavailable")}</p></section> : <>
      {editable ? <SettingsEditor data={data} section={section} character={character} panel={panel}
        profile={profile} revision={revision} pending={save.blocked || !!query.error || awaitingReadback}
        workspace={workspace} setWorkspace={setWorkspace} onSave={(changes) => {
          setSubmitted({ revision, previousReceipt: save.receipt });
          save.submit({ action: `set_${panel}`, request_id: crypto.randomUUID(),
            parameters: { profile, expected_revision: revision, changes } });
        }} /> : <ProfileFieldList fields={data.fields.filter((field) => field.section === section)}
          renderValue={(field) => {
            const value = data.values?.[field.key];
            return isPartyBuffs(value) ? <PartyBuffSettings character={character} buffs={value}
              ranks={data.party_buff_ranks} /> : (
              typeof value === "boolean"
                ? <span className="badge" data-tone={value ? "ok" : undefined}>{t(value ? "on" : "off")}</span>
                : displayValue(field, value, locale)
            );
          }} />}
      {canWrite && !editable && <p className="muted">{t("requiresFresh", { panel: title })}</p>}
      {awaitingReadback && <p role="status">{t("waitingForSavedSettings")}</p>}
    </>}
    {canWrite && <ProfileSaveFeedback save={save} label={t("saveLabel", { panel: title })} />}
  </div>;
  if (externalSection !== undefined) {
    return <div hidden={!visible}>
      <section className="profile-settings" aria-label={t("panelAndSection", { panel: title, section: profileFieldLabel(section, locale) })}>{content}{passwordEditor}</section>
    </div>;
  }
  if (expanded) {
    return <section className="profile-settings" aria-label={savedSettings}>{content}{passwordEditor}</section>;
  }
  return (
    <details className="panel profile-settings" open={open} onToggle={(e) => setOpen(e.currentTarget.open)}>
      <summary>{savedSettings}</summary>
      {open && <>{content}{passwordEditor}</>}
    </details>
  );
}
