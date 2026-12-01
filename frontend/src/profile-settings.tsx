import { Fragment, useEffect, useId, useState, type ReactNode } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { ApiError, api, post, type Character } from "./lib/api";
import { useLiveView } from "./lib/live-views";
import { MatchingPasswordEditor } from "./matching-password";
import { profileLabel } from "./native-selection";
import { useSocial } from "./social";

type PartyBuffAssignments = Record<string, string[]>;
type PartyBuffRank = { id: number; name: string; level: number | null };
type Setting = number | boolean | string | string[] | PartyBuffAssignments;
type Draft = Exclude<Setting, number>;
type Panel = "protection" | "attack" | "town" | "pick_filter" | "party" | "training" | "trace"
  | "auto_configure" | "bot_notifications" | "pet" | "quest_options" | "trade_options" | "stall_options" | "exchange"
  | "academy" | "guild";
type SkillGroup = "attack" | "buff" | "healing" | "resurrect" | "imbue";
type SkillOption = { name: string; level: number | null; groups: SkillGroup[]; normal_only: boolean };

const panelTitles: Record<Panel, string> = {
  attack: "Attack", protection: "Protection", town: "Town", party: "Party",
  pick_filter: "Pick filter",
  training: "Training", trace: "Trace", auto_configure: "Auto configure",
  bot_notifications: "Bot notifications", pet: "Pet", quest_options: "Quest", trade_options: "Trade", stall_options: "Stall",
  exchange: "Exchange", academy: "Academy", guild: "Guild",
};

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
  choices?: { value: string; label: string; read_only?: boolean }[];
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
export type FlowerPosition = { region: number; x: number; y: number };
export type FlowerSlot = { enabled: boolean; item: string | null; position: FlowerPosition | null };
export type SavedTrainingFlowers = { enabled: boolean | null; slots: (FlowerSlot | null)[] | null };
type LureScript = {
  assigned: boolean;
  revision: string | null;
  local_scripts: { id: string; label: string }[] | null;
};
type Profile = {
  profile: string | null;
  at: number | null;
  values: Record<string, Setting> | null;
  revision: string | null;
  matching_password_revision?: string | null;
  fields: Field[];
  skill_options?: SkillOption[];
  party_buff_ranks?: Record<string, PartyBuffRank[]> | null;
  areas?: SavedTrainingArea[] | null;
  area_revision?: string | null;
  local_scripts?: { id: string; label: string }[] | null;
  saved_area_scripts?: { id: string; label: string }[] | null;
  conditions?: SavedTrainingCondition[] | null;
  condition_revision?: string | null;
  flowers?: SavedTrainingFlowers | null;
  flower_revision?: string | null;
  flower_choices?: { value: string; label: string }[];
  lure_script?: LureScript | null;
};
export type ProfileUpdate = {
  action: `set_${Panel}`;
  request_id: string;
  parameters: { profile: string; expected_revision: string; changes: Record<string, Setting> };
};

const unitLabel: Record<Field["unit"], string> = {
  toggle: "", percent: "%", integer_percent: "%", count: "", minutes: "min", seconds: "s", clock: "", ms: "ms",
  distance: "units", ordered_names: "", invite_rules: "", player_names: "", skill_names: "", player_name: "", choice: "", skill_name: "", text: "", level: "",
  party_buffs: "",
};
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

function displayValue(field: Field, setting: Setting | undefined) {
  if (setting === undefined) return "Unavailable";
  if (Array.isArray(setting)) return setting.length ? setting.join(" → ") : "Empty";
  if (typeof setting === "boolean") return setting ? "On" : "Off";
  if (typeof setting === "string") {
    return (field.choices?.find((choice) => choice.value === setting)?.label ?? setting) || "Empty";
  }
  if (isPartyBuffs(setting)) {
    return Object.entries(setting).map(([skill, names]) => `${skill}: ${names.join(", ") || "No recipients"}`).join(" · ");
  }
  return [setting.toLocaleString(), unitLabel[field.unit]].filter(Boolean).join(" ");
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

function sameSetting(first: Setting | undefined, second: Setting) {
  if (!Array.isArray(first) || !Array.isArray(second)) return first === second;
  return first.length === second.length && first.every((name, i) => name === second[i]);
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
        {group && <h3 className="card-label settings-group-label">{group}</h3>}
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
                    <label className="settings-row-label" htmlFor={controlId}>{field.label}</label>
                  ) : (
                    <span className="settings-row-label">{field.label}</span>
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
              <h3 className="card-label settings-group-label">{group}</h3>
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

function OrderedSettings({ field, names, pending, skillOptions, playerSuggestions, groupSwitcher, onChange }: {
  field: Field; names: string[]; pending: boolean; skillOptions?: SkillOption[];
  playerSuggestions?: Map<string, string>; groupSwitcher?: ReactNode; onChange: (names: string[]) => void;
}) {
  const [name, setName] = useState("");
  const [showAll, setShowAll] = useState(false);
  const [search, setSearch] = useState("");
  const skillNames = field.unit === "skill_names";
  const membership = field.unit === "invite_rules" || field.unit === "player_names" || skillNames;
  const group = field.skill_group;
  const available = skillNames && group ? (skillOptions ?? []).filter((skill) => !names.includes(skill.name)
    && (!skill.normal_only || group === "attack") && (skill.groups.includes(group) || showAll && group !== "resurrect")
    && skill.name.toLowerCase().includes(search.trim().toLowerCase())) : [];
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
            <h3>Skills</h3>
            <div className="actions">
              {group !== "resurrect" && (
                <Button type="button" size="xs" variant={showAll ? "secondary" : "ghost"} aria-pressed={showAll}
                  onClick={() => setShowAll(!showAll)}>
                  Show all skills
                </Button>
              )}
              <input
                type="search"
                className="skill-picker-search"
                aria-label={`Filter skills for ${field.label}`}
                placeholder="Filter"
                value={search}
                onChange={(event) => setSearch(event.target.value)}
              />
            </div>
          </div>
          {available.length === 0 ? (
            <p className="muted">No matching learned skills.</p>
          ) : (
            <ul className="divided-list skill-picker-list" aria-label={`Available skills for ${field.label}`}>
              {available.map((skill) => (
                <li key={skill.name} className="row skill-picker-row">
                  <span className="skill-picker-name">{skill.name.trim()}</span>
                  <div className="actions">
                    {skill.level != null && <small className="muted">Lv {skill.level}</small>}
                    <Button
                      type="button"
                      size="xs"
                      variant="outline"
                      disabled={pending || names.length >= 48}
                      onClick={() => onChange([...names, skill.name])}
                    >
                      Add
                    </Button>
                  </div>
                </li>
              ))}
            </ul>
          )}
        </section>
        <section className="panel skill-picker-card">
          <div className="row skill-picker-head">
            <h3>In order</h3>
            {groupSwitcher ?? <span className="badge">{field.label} ({names.length})</span>}
          </div>
          {names.length === 0 ? (
            <p className="muted">No skills in order yet.</p>
          ) : (
            <ol className="divided-list skill-picker-list" aria-label={field.label}>
              {names.map((entry, index) => {
                const level = levelByName?.get(entry);
                return (
                  <li key={`${entry}:${index}`} className="row skill-picker-row">
                    <div className="actions">
                      <span className="skill-order-index">{index + 1}</span>
                      <span className="skill-picker-name">{entry.trim()}</span>
                    </div>
                    <div className="actions">
                      {level != null && <small className="muted">Lv {level}</small>}
                      <Button type="button" size="icon-xs" variant="ghost" disabled={pending || index === 0}
                        aria-label={`Move ${entry} at position ${index + 1} up in ${field.label}`}
                        onClick={() => move(index, index - 1)}>↑</Button>
                      <Button type="button" size="icon-xs" variant="ghost" disabled={pending || index === names.length - 1}
                        aria-label={`Move ${entry} at position ${index + 1} down in ${field.label}`}
                        onClick={() => move(index, index + 1)}>↓</Button>
                      <Button type="button" size="icon-xs" variant="ghost" disabled={pending}
                        aria-label={`Remove ${entry} at position ${index + 1} from ${field.label}`}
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
    {names.length === 0 ? <span className="muted">Empty</span> : <ol className="divided-list settings-order-list" aria-label={field.label}>
      {names.map((entry, index) => <li key={index} className="row">
        <span>{index + 1}. {entry}</span>
        <span className="actions">
          <Button type="button" size="icon-xs" variant="outline" disabled={pending || index === 0}
            aria-label={`Move ${entry} at position ${index + 1} up in ${field.label}`}
            onClick={() => move(index, index - 1)}>↑</Button>
          <Button type="button" size="icon-xs" variant="outline" disabled={pending || index === names.length - 1}
            aria-label={`Move ${entry} at position ${index + 1} down in ${field.label}`}
            onClick={() => move(index, index + 1)}>↓</Button>
          {membership && <Button type="button" size="icon-xs" variant="outline" disabled={pending}
            aria-label={`Remove ${entry} at position ${index + 1} from ${field.label}`}
            onClick={() => onChange(names.filter((_, position) => position !== index))}>×</Button>}
        </span>
      </li>)}
    </ol>}
    {membership && <div className="actions">
      {playerSuggestions && playerSuggestions.size > 0 && <select aria-label="Observed player"
        value={playerSuggestions.has(name) ? name : ""} disabled={pending || names.length >= 48}
        onChange={(event) => setName(event.target.value)}>
        <option value="">Pick an observed player</option>
        {[...playerSuggestions].map(([player, source]) => (
          <option value={player} key={player} disabled={names.includes(player)}>{player} · {source}</option>
        ))}
      </select>}
      <input type="text" aria-label={`Player name for ${field.label}`} placeholder="Player name"
        maxLength={64} value={name} disabled={pending || names.length >= 48}
        aria-invalid={name !== "" && !exactPlayerName.test(name)}
        onChange={(event) => setName(event.target.value)} />
      <Button type="button" size="sm" variant="outline" disabled={!canAdd} onClick={() => {
        onChange([...names, newEntry]);
        setName("");
      }}>Add</Button>
      {field.unit === "invite_rules" && <small className="muted">New entries match one exact player name.</small>}
    </div>}
  </div>;
}

function PartyBuffSettings({ character, buffs, ranks, pending = false, onChange }: {
  character: Character; buffs: PartyBuffAssignments; ranks?: Profile["party_buff_ranks"];
  pending?: boolean; onChange?: (buffs: PartyBuffAssignments) => void;
}) {
  const [showAll, setShowAll] = useState(false);
  const [selected, setSelected] = useState<string>();
  const social = useSocial(String(character.id), onChange !== undefined);
  const observations = social.data?.fresh ? social.data.observations : undefined;
  const suggestions = new Map<string, string>();
  for (const player of observations?.players?.rows ?? []) {
    if (exactPlayerName.test(player.name)) {
      suggestions.set(player.name, observations?.players?.source === "nearby" ? "Nearby" : "Party");
    }
  }
  for (const player of observations?.party ?? []) {
    if (exactPlayerName.test(player.name)) suggestions.set(player.name, "Party");
  }
  if (!suggestions.has(character.name) && exactPlayerName.test(character.name)) {
    suggestions.set(character.name, "This character");
  }
  const all = Object.keys(buffs).sort((left, right) => left.localeCompare(right));
  const learned = (key: string) => ranks && Object.hasOwn(ranks, key) ? ranks[key] : [];
  const visible = showAll ? all : all.filter((key) => learned(key).length || buffs[key].length);
  const skill = selected && visible.includes(selected) ? selected : visible[0];
  if (all.length === 0) return <p>No saved party buff rows.</p>;
  return <div className="stack">
    <div className="actions">
      <Button type="button" size="sm" variant="outline" aria-pressed={showAll} onClick={() => setShowAll(!showAll)}>
        {showAll ? "Learned and assigned" : `Show all ${all.length}`}
      </Button>
      {skill && <select aria-label="Party buff skill" value={skill} onChange={(event) => setSelected(event.target.value)}>
        {visible.map((key) => <option key={key} value={key}>{key} · {buffs[key].length} recipients</option>)}
      </select>}
    </div>
    {!skill ? <p>{ranks == null ? "Learned party buffs unavailable." : "No learned or assigned party buffs."}</p> : <>
      {learned(skill).length > 0 ? <p className="muted">
        {learned(skill).map(({ name, level }) => `${name.trim()}${level == null ? "" : ` Lv ${level}`}`).join(" · ")}
      </p> : <p className="muted">{ranks == null ? "Learned ranks unavailable." : "No learned rank for this buff."}</p>}
      {onChange ? <>
        <OrderedSettings key={skill} field={{ section: "Party", key: skill, label: `${skill} recipients`, unit: "player_names" }}
          names={buffs[skill]} pending={pending} playerSuggestions={suggestions}
          onChange={(names) => onChange({ ...buffs, [skill]: names })} />
        {observations?.party == null && <small>Current party roster unavailable.</small>}
        {observations?.players?.source !== "nearby" && <small>Nearby player suggestions unavailable.</small>}
      </> : <p>{buffs[skill].join(", ") || "No recipients."}</p>}
    </>}
  </div>;
}

function SettingsEditor({ data, section, character, profile, pending, panel, onSave }: {
  data: Profile; section: string; character: Character; profile: string; pending: boolean;
  panel: Panel;
  onSave: (changes: Record<string, Setting>) => void;
}) {
  const [draft, setDraft] = useState<Record<string, Draft>>({});
  const [review, setReview] = useState(false);
  const [selectedSkillList, setSelectedSkillList] = useState<string>();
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
      const changed = Object.entries(next).filter(([key, names]) => !sameSetting(previous[key], names));
      if (!changed.length) return [];
      return [{
        field,
        previous: Object.fromEntries(changed.map(([key]) => [key, previous[key]])),
        next: Object.fromEntries(changed),
      }];
    }
    return sameSetting(next, previous) ? [] : [{ field, previous, next }];
  });
  const invalid = edits.some(({ next }) => next === undefined);
  const desired = (key: string) => edits.find(({ field }) => field.key === key)?.next ?? data.values?.[key];
  const [lower, upper] = matchingLevelKeys.map(desired);
  const invalidMatchingLevels = panel === "party" && edits.some(({ field }) => matchingLevelKeys.includes(field.key))
    && (typeof lower !== "number" || typeof upper !== "number" || lower > upper);
  const invalidAcademyTarget = panel === "academy" && academyJoinTargets.some(([enable, target]) => (
    edits.some(({ field }) => field.key === enable || field.key === target)
    && desired(enable) === true && !String(desired(target) ?? "").trim()
  ));
  const ready = !pending && edits.length > 0 && !invalid && !invalidMatchingLevels && !invalidAcademyTarget;
  function change(key: string, raw: Draft) {
    setDraft((previous) => ({ ...previous, [key]: raw }));
    setReview(false);
  }
  function toggleBulk(enabled: boolean) {
    const changes = Object.fromEntries(bulkFields.map((field) => [field.key, enabled]));
    setDraft((previous) => ({ ...previous, ...changes }));
    setReview(false);
  }
  function save() {
    if (!ready) return;
    const changes: Record<string, Setting> = {};
    for (const { field, next } of edits) {
      if (next === undefined) return;
      changes[field.key] = next;
    }
    setReview(false);
    onSave(changes);
  }
  const skillGroupSwitcher = skillLists.length > 1 ? (
    <select aria-label="Skill group" value={skillList} onChange={(event) => {
      setSelectedSkillList(event.target.value);
      setReview(false);
    }}>
      {skillLists.map((field) => {
        const listVal = draft[field.key] ?? data.values?.[field.key];
        const count = Array.isArray(listVal) ? listVal.length : 0;
        return <option key={field.key} value={field.key}>{field.label} ({count})</option>;
      })}
    </select>
  ) : undefined;
  return <div className="stack">
    {bulkFields.length > 0 && <div className="actions" role="group" aria-label={`${section} bulk choices`}>
      {[true, false].map((enabled) => <Button key={String(enabled)} type="button" size="sm" variant="outline"
        disabled={pending || bulkFields.every((field) => (draft[field.key] ?? data.values?.[field.key]) === enabled)}
        onClick={() => toggleBulk(enabled)}>{enabled ? "Enable all" : "Disable all"}</Button>)}
    </div>}
    <ProfileFieldList fields={sectionFields} interactive renderValue={(field, controlId) => {
      const previous = data.values?.[field.key];
      const raw = draft[field.key];
      const unit = unitLabel[field.unit];
      const readOnly = usesChoices(field) && !field.choices?.some((choice) => !choice.read_only);
      const passwordStatus = passwordStatusKeys[field.key];
      const needsPassword = passwordStatus !== undefined && previous === false
        && data.values?.[passwordStatus] !== "configured";
      const inactiveMinimum = field.key === "stall.Count"
        && (draft["stall.Automatic Stall"] ?? data.values?.["stall.Automatic Stall"]) !== true;
      if (isPartyBuffs(previous)) {
        return <PartyBuffSettings character={character} buffs={isPartyBuffs(raw) ? raw : previous}
          ranks={data.party_buff_ranks} pending={pending} onChange={(buffs) => change(field.key, buffs)} />;
      }
      return previous === undefined || readOnly ? displayValue(field, previous) : Array.isArray(previous) ? (
        <OrderedSettings field={field} names={Array.isArray(raw) ? raw : previous} pending={pending} skillOptions={data.skill_options}
          groupSwitcher={field.unit === "skill_names" ? skillGroupSwitcher : undefined}
          onChange={(names) => change(field.key, names)} />
      ) : typeof previous === "boolean" ? (
        <input id={controlId} type="checkbox" aria-label={field.label} checked={(raw ?? previous) === true}
          disabled={pending || needsPassword} onChange={(event) => change(field.key, event.target.checked)} />
      ) : usesChoices(field) ? (
        <div className="stack">
          <select id={controlId} aria-label={field.label} value={typeof raw === "string" ? raw : String(previous)}
            aria-invalid={raw !== undefined && parseValue(field, raw) === undefined}
            disabled={pending} onChange={(event) => change(field.key, event.target.value)}>
            {field.choices?.map((choice) => (
              <option key={choice.value} value={choice.value} disabled={choice.read_only}>{choice.label}</option>
            ))}
          </select>
          {field.choices_available === false && <small className="muted">Learned choices unavailable</small>}
          {field.choices_available === true && !field.choices?.some((choice) => choice.value && !choice.read_only)
            && <small className="muted">No matching learned skills</small>}
        </div>
      ) : field.unit === "player_name" || field.unit === "text" ? (
        <input id={controlId} type="text" aria-label={field.label} value={typeof raw === "string" ? raw : String(previous)}
          maxLength={field.unit === "player_name" ? 64 : maximum(field)} disabled={pending}
          aria-invalid={raw !== undefined && parseValue(field, raw) === undefined}
          onChange={(event) => change(field.key, event.target.value)} />
      ) : field.unit === "clock" ? (
        <input id={controlId} type="time" aria-label={field.label} step={60} value={typeof raw === "string" ? raw : String(previous)}
          disabled={pending} aria-invalid={raw !== undefined && parseValue(field, raw) === undefined}
          onChange={(event) => change(field.key, event.target.value)} />
      ) : (
        <span className="protection-value">
          <input id={controlId} type="number" aria-label={unit ? `${field.label} (${unit})` : field.label}
            min={minimum(field)} max={maximum(field)} step={fractional(field) ? "any" : "1"}
            aria-invalid={raw !== undefined && parseValue(field, raw) === undefined}
            value={typeof raw === "string" ? raw : previous} disabled={pending || inactiveMinimum}
            onChange={(event) => change(field.key, event.target.value)} />
          {unit && <span className="muted">{unit}</span>}
        </span>
      );
    }} />
    {invalid && <p role="alert">Check the highlighted settings before saving.</p>}
    {invalidMatchingLevels && <p role="alert">Both matching levels must be available, and the minimum must be at most the maximum.</p>}
    {invalidAcademyTarget && <p role="alert">Enter the player name or title for each enabled academy join option.</p>}
    {review && <section className="panel stack" aria-label={`Review ${panelTitles[panel].toLowerCase()} changes`}>
      <h3>Review {panelTitles[panel].toLowerCase()} changes</h3>
      <p>Save to {character.name} on {character.server} and reload {profileLabel(profile)} in phBot.</p>
      <ul className="divided-list">{edits.map(({ field, previous, next }) => <li key={field.key}>
        <strong>{field.section} · {field.label}</strong>: {displayValue(field, previous)} → {displayValue(field, next)}
      </li>)}</ul>
    </section>}
    {edits.length > 0 && <div className="actions">
      {review ? <>
        <Button disabled={!ready} onClick={save}>Confirm save</Button>
        <Button variant="outline" onClick={() => setReview(false)}>Cancel review</Button>
      </> : <Button disabled={!ready} onClick={() => setReview(true)}>Review changes ({edits.length})</Button>}
      <Button variant="outline" disabled={pending} onClick={() => {
        setDraft({});
        setReview(false);
      }}>Discard changes</Button>
    </div>}
  </div>;
}

export function reportedSettingsRevision(panel: Panel, character: Character) {
  const value = character[`${panel}_edit_revision`];
  return typeof value === "string" ? value : null;
}

export function useSavedProfileSettings(id: string, character: Character, panel: Panel, observe = true) {
  return useQuery({
    meta: { characterAccess: true },
    queryKey: [panel, id, character.profile, reportedSettingsRevision(panel, character),
      panel === "training" ? character.training_area_edit_revision : null,
      panel === "training" ? character.saved_training_script_revision : null,
      panel === "training" ? character.training_conditions_edit_revision : null,
      panel === "training" ? character.training_flowers_edit_revision : null,
      panel === "party" || panel === "academy" ? character[`${panel}_password_revision`] : null,
      panel === "attack" ? character.lure_script_revision : null],
    queryFn: () => api<Profile>(`/api/characters/${encodeURIComponent(id)}/${panel}`),
    enabled: observe,
    refetchInterval: observe ? 15000 : false,
  });
}

export function useProfileSave<Request = ProfileUpdate>(id: string, csrf: string, canWrite: boolean) {
  const [last, setLast] = useState<string | null>(null);
  const [attempt, setAttempt] = useState<Request | null>(null);
  const client = useQueryClient();
  const target = `/api/characters/${encodeURIComponent(id)}/commands`;
  const queryKey = ["commands", id];
  const observeReceipts = canWrite && last !== null;
  const streaming = useLiveView({ topic: "commands", character: Number(id), receipt: null }, queryKey, observeReceipts);
  const receipts = useQuery({
    queryKey, meta: { characterAccess: true }, enabled: observeReceipts,
    queryFn: ({ signal }) => api<{ commands: { id: string; status: string }[] }>(target, { signal }),
    refetchInterval: (query) => {
      if (streaming) return false;
      const status = query.state.data?.commands.find((command) => command.id === last)?.status;
      return status === undefined || status === "queued" || status === "dispatched" ? 1500 : false;
    },
    refetchOnWindowFocus: !streaming,
  });
  const write = useMutation({
    mutationFn: (request: Request) => post<{ id: string }>(target, csrf, request),
    onSuccess: ({ id: command }) => {
      setLast(command);
      setAttempt(null);
      void client.invalidateQueries({ queryKey: ["commands", id] });
    },
    onError: (error) => {
      if (error instanceof ApiError && error.status < 500) setAttempt(null);
    },
  });
  const status = receipts.data?.commands.find((command) => command.id === last)?.status;
  const pending = write.isPending || (last !== null && (status === undefined || status === "queued" || status === "dispatched"));
  const blocked = !canWrite || !csrf || pending || attempt !== null;
  function submit(request: Request) {
    if (blocked) return;
    setAttempt(request);
    write.mutate(request);
  }
  return {
    status, blocked, pending, submit,
    receiptError: receipts.error,
    error: write.error,
    retry: attempt && canWrite && csrf ? () => { if (!pending) write.mutate(attempt); } : null,
  };
}

type SaveFeedback = Pick<ReturnType<typeof useProfileSave>, "status" | "receiptError" | "error" | "retry" | "pending">;

export function ProfileSaveFeedback({ save, label }: { save: SaveFeedback; label: string }) {
  return <>
    {save.status && <p role="status">{label} · {save.status}</p>}
    {save.receiptError && <p role="alert">Unable to load the save receipt.</p>}
    {save.error && <div className="actions">
      <p role="alert">{save.error.message}</p>
      {save.retry && <Button variant="outline" disabled={save.pending} onClick={save.retry}>Retry same request</Button>}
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
  return <section className="stack" aria-label="Lure script assignment">
    <h3>Lure script file</h3>
    <p>{sample == null ? "Saved script status unavailable."
      : sample.assigned ? "A script is assigned in phBot." : "No script is assigned."}</p>
    {eligible && <>
      {scripts.length === 0 && <p>No eligible lure script files were reported by this phBot installation.</p>}
      {(assigned || scripts.length > 0) && <label>File on the phBot PC{" "}
        <select value={choice || clear ? selected : ""} disabled={save.blocked} onChange={(event) => {
          setSelected(event.target.value);
          setReview(undefined);
        }}>
          <option value="">Choose a file</option>
          {assigned && <option value="clear">Clear assignment</option>}
          {scripts.map((script) => <option key={script.id} value={script.id}>{script.label}</option>)}
        </select>
      </label>}
      {confirmed && <p>{clear ? "Clear the lure script for" : `Assign ${choice?.label} to`}
        {" "}{character.name} in {profileLabel(confirmed.profile)}.</p>}
      {review && !confirmed && <p role="status">The saved profile or file choices changed. Review the current selection.</p>}
      {(assigned || scripts.length > 0) && <div className="actions">
        {confirmed ? <>
          <Button type="button" disabled={save.blocked} onClick={() => {
            save.submit({ action: "assign_training_script", request_id: crypto.randomUUID(), parameters: confirmed });
            setReview(undefined);
            setSelected("");
          }}>{clear ? "Confirm removal" : "Confirm assignment"}</Button>
          <Button type="button" variant="outline" onClick={() => setReview(undefined)}>Cancel review</Button>
        </> : <Button type="button" disabled={!proposed || save.blocked} onClick={() => setReview(proposed)}>
          {clear ? "Review removal" : "Review assignment"}
        </Button>}
      </div>}
    </>}
    {canWrite && <ProfileSaveFeedback save={save} label="Lure script change" />}
  </section>;
}

export function SavedProfileSettings({
  id, character, csrf, canWrite, panel, expanded = false, section: externalSection, visible = true,
}: {
  id: string; character: Character; csrf: string; canWrite: boolean; panel: Panel;
  expanded?: boolean; section?: string; visible?: boolean;
}) {
  const [open, setOpen] = useState(expanded);
  const [localSection, setSection] = useState({
    attack: "Attack", protection: "Potions", town: "Options", party: "Options", training: "Collision", trace: "Options",
    pick_filter: "Options",
    auto_configure: "Options",
    bot_notifications: "Events", pet: "Attack pet", quest_options: "Options", trade_options: "Options", stall_options: "Options",
    exchange: "Exchange", academy: "Options", guild: "Invitations",
  }[panel]);
  const section = externalSection ?? localSection;
  const observe = visible && (open || externalSection !== undefined);
  const reportedRevision = reportedSettingsRevision(panel, character);
  const title = panelTitles[panel];
  const query = useSavedProfileSettings(id, character, panel, observe);
  const save = useProfileSave(id, csrf, canWrite);
  const data = query.data;
  const profile = data?.profile;
  const revision = data?.revision;
  const editable = canWrite && character.online && profile != null && profile === character.profile
    && revision != null && revision === reportedRevision;
  const passwordPanel = panel === "party" && section === "Matching" ? panel
    : panel === "academy" && section === "Options" ? panel : null;
  const passwordEditor = visible && canWrite && passwordPanel && <MatchingPasswordEditor key={`${id}:${passwordPanel}`}
    id={id} name={character.name} panel={passwordPanel} profile={profile ?? null} csrf={csrf}
    revision={editable && !query.error ? data?.matching_password_revision ?? null : null}
    configured={data?.values?.[`${passwordPanel}.password_status`] === "configured"}
    required={data?.values?.[passwordPanel === "party" ? "party.Require Password" : "academy.Matching Require Password"] === true}
    busy={save.blocked || !editable} />;
  const content = query.error ? <p role="alert">{query.error.message}</p> : !data ? (
    <p role="status">Loading profile…</p>
  ) : <div className="stack">
    {externalSection === undefined && (data.values !== null || data.lure_script != null)
      && <div className="segmented" role="group" aria-label={`${title} sections`}>
        {[...new Set(data.fields.map((field) => field.section))].map((name) => (
          <Button key={name} type="button" variant={section === name ? "default" : "outline"}
            aria-pressed={section === name} onClick={() => setSection(name)}>{name}</Button>
        ))}
    </div>}
    <p className="profile-meta-bar">
      {data.profile === null ? "Active profile unavailable" : `Profile: ${profileLabel(data.profile)}`}
      {data.at !== null && ` · Sampled ${new Date(data.at * 1000).toLocaleString()}`}
    </p>
    {panel === "attack" && section === "Lure" && <section className="panel">
      <LureScriptAssignment id={id} character={character}
        csrf={csrf} canWrite={canWrite} sample={data.lure_script} profile={data.profile} />
    </section>}
    {data.values === null ? <section className="panel empty"><p>Saved settings unavailable for this profile.</p></section> : <>
      {editable ? <SettingsEditor key={revision} data={data} section={section} character={character} panel={panel}
        profile={profile} pending={save.blocked} onSave={(changes) => {
          save.submit({ action: `set_${panel}`, request_id: crypto.randomUUID(),
            parameters: { profile, expected_revision: revision, changes } });
        }} /> : <ProfileFieldList fields={data.fields.filter((field) => field.section === section)}
          renderValue={(field) => {
            const value = data.values?.[field.key];
            return isPartyBuffs(value) ? <PartyBuffSettings character={character} buffs={value}
              ranks={data.party_buff_ranks} /> : (
              typeof value === "boolean"
                ? <span className="badge" data-tone={value ? "ok" : undefined}>{value ? "On" : "Off"}</span>
                : displayValue(field, value)
            );
          }} />}
      {canWrite && !editable && <p className="muted">Editing requires a fresh saved profile from a publisher with {title} editing enabled.</p>}
    </>}
    {canWrite && <ProfileSaveFeedback save={save} label={`${title} save`} />}
  </div>;
  if (externalSection !== undefined) {
    return <div hidden={!visible}>
      <section className="profile-settings" aria-label={`${title} ${section.toLowerCase()}`}>{content}{passwordEditor}</section>
    </div>;
  }
  if (expanded) {
    return <section className="profile-settings" aria-label={`Saved ${title.toLowerCase()} settings`}>{content}{passwordEditor}</section>;
  }
  return (
    <details className="panel profile-settings" open={open} onToggle={(e) => setOpen(e.currentTarget.open)}>
      <summary>Saved {title.toLowerCase()} settings</summary>
      {open && <>{content}{passwordEditor}</>}
    </details>
  );
}
