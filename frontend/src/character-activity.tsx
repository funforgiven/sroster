import { useEffect, useState } from "react";
import { skipToken, useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { Button } from "./components/ui/button";
import { activityCopy, petLabels } from "./lib/activity-copy";
import { characterTabs } from "./lib/character-tabs";
import { useCopy, useLocale } from "./lib/locale";
import type { NativeSearchLocale } from "./lib/native-labels";
import { identifiablePetCargo, observedPetPresence, type PetKind } from "./lib/pet-observations";
import { questCopy } from "./lib/quest-copy";
import { activeQuestMatcher, questNpcLabel, targetLabel, type ActiveQuestNpc } from "./lib/quest-labels";
import type { TownShops } from "./lib/town-goods";
import { api, readableQueryData, type Character } from "./lib/api";
import { display, useCharacterContainers } from "./measurements";
import { ItemCountSummary, SlotGrid } from "./inventory-grid";
import { ProfileSaveFeedback, SavedProfileSettings } from "./profile-settings";
import {
  AllQuests, QuestChangeReview, QuestDetails, QuestRowMenu, QuestScriptPicker,
  useQuestCatalog, useQuestRuleSave, type ActiveQuestObjective, type Changes, type QuestEditorProps, type QuestSelection,
  type ScriptEdit,
} from "./quest-catalog";
import { RequestErrorText } from "./request-error-text";
import { useLiveView } from "./lib/live-views";
import { useSession } from "./lib/session";
import { useCharacterTab } from "./lib/use-character-tab";

type Quest = {
  id: number;
  name: string;
  code: string | null;
  npcs: ActiveQuestNpc[];
  objectives_completed: boolean | null;
  completed: boolean | null;
  objectives?: ActiveQuestObjective[];
};
type Pet = {
  kind: PetKind;
  name: string | null;
  code: string | null;
  model: number | null;
  model_name?: string;
  hp: number | null;
  hp_max: number | null;
  level: number | null;
  mounted: boolean | null;
};
type Activity = {
  at: number | null;
  fresh: boolean;
  search_locale?: NativeSearchLocale;
  pet_presence?: Record<"attack" | "transport" | "pickup" | "fellow" | "unknown", boolean | null>;
  observations: { quests: Quest[] | null; pets: Pet[] | null; mastery?: Mastery; town_shops?: TownShops } | null;
};
export type AutoMastery = { gap: number; masteries: string[]; skills: string[] };
export type Mastery = {
  profile: string | null;
  disciplines: { id: number; name: string; level: number | null; category?: string | null }[] | null;
  skills: { id: number; name: string; mastery: number | null; level: number | null; active: boolean | null; can_cast: boolean | null; book?: number }[] | null;
  catalog: { id: number; mastery: number; series: number | null; name: string; required_level: number }[] | null;
  auto: AutoMastery | null;
  edit_revision: string | null;
};

const activityTopics = { pets: "pets", quests: "active_quests", mastery: "masteries", town_shops: "town_shops" } as const;

export function useActivity(id: string, focus?: keyof typeof activityTopics) {
  const cacheScope = useSession(false).data?.cache_scope;
  const key = ["character-activity", id, focus, cacheScope];
  const live = useLiveView({ topic: activityTopics[focus ?? "pets"], character: Number(id) }, key, !!focus && !!cacheScope);
  const query = focus ? `?${focus}_only=true` : "";
  return useQuery({
    queryKey: key,
    meta: { characterAccess: true },
    enabled: !!cacheScope,
    queryFn: cacheScope ? ({ signal }) => api<Activity>(`/api/characters/${encodeURIComponent(id)}/activity${query}`, { signal, cacheScope }) : skipToken,
    refetchInterval: live ? false : 10000,
    refetchOnWindowFocus: !live,
  });
}

export function ActivityStatus({ result }: { result: ReturnType<typeof useActivity> }) {
  const t = useCopy(activityCopy);
  const locale = useLocale();
  const frame = readableQueryData(result);
  if (!frame && result.error) return <p role="alert"><RequestErrorText error={result.error} /></p>;
  if (result.isPending) return <p role="status">{t("loading")}</p>;
  if (frame?.at == null) return <p>{t("waiting")}</p>;
  const at = new Date(frame.at * 1000);
  return <p className="muted activity-observation">
    <span className="activity-observation-state" data-stale-label={t("stale")}>
      <span>{t(frame.fresh && !result.error ? "observed" : "stale")}</span>
    </span>{" "}
    <time dateTime={at.toISOString()}>{at.toLocaleString(locale)}</time></p>;
}

const questStates = ["incomplete", "objectivesComplete", "complete", "unknownState"] as const;
function questState(quest: Quest) {
  if (quest.completed === true) return questStates[2];
  if (quest.objectives_completed === true) return questStates[1];
  if (quest.objectives_completed === false && quest.completed === false) return questStates[0];
  return questStates[3];
}

const questViews = Object.values(characterTabs.quest);

export function CharacterQuests({ id, character, csrf, canWrite }: QuestEditorProps) {
  const t = useCopy(questCopy);
  const [view, setView] = useCharacterTab(id, "quest");
  return <div className="stack">
    <div className="segmented" role="group" aria-label={t("views")}>
      {questViews.map((name) => <Button key={name} type="button"
        variant="ghost" aria-pressed={view === name}
        onClick={() => setView(name)}>{t(name)}</Button>)}
    </div>
    {view === "active" && <ActiveQuests id={id} character={character} csrf={csrf} canWrite={canWrite} />}
    {view === "all" && <AllQuests id={id} character={character} csrf={csrf} canWrite={canWrite} />}
    <SavedProfileSettings id={id} character={character} csrf={csrf} canWrite={canWrite} panel="quest_options"
      section="Options" visible={view === "options"} />
  </div>;
}

type ActiveQuestEdit = { scope: string; id: number; code: string } & (
  { kind: "script"; chosen: string } | { kind: "review"; changes: Changes; script?: ScriptEdit }
);
type QuestIdentity = Pick<Quest, "id" | "code">;

function ActiveQuests({ id, character, csrf, canWrite }: QuestEditorProps) {
  const t = useCopy(questCopy);
  const result = useActivity(id, "quests");
  const activity = readableQueryData(result);
  const quests = activity?.observations?.quests ?? null;
  const catalogScope = JSON.stringify(quests?.map(({ id, code }) => [id, code]) ?? []);
  const catalog = useQuestCatalog(id, { active: "true", limit: "128" }, character, !!quests?.length, catalogScope);
  const { saved, editProfile, scope, submit } = useQuestRuleSave({ id, character, csrf, canWrite }, catalog);
  const [search, setSearch] = useState("");
  const [status, setStatus] = useState("");
  const [order, setOrder] = useState("name");
  const [menu, setMenu] = useState<(QuestIdentity & { anchor?: Element }) | null>(null);
  const [viewing, setViewing] = useState<QuestIdentity | null>(null);
  const [editing, setEditing] = useState<ActiveQuestEdit | null>(null);
  useEffect(() => {
    function stillActive(quest: QuestIdentity | null) {
      return quest && quests?.some(({ id, code }) => id === quest.id && code === quest.code);
    }
    setMenu((current) => stillActive(current) ? current : null);
    setViewing((current) => stillActive(current) ? current : null);
    setEditing((current) => stillActive(current) ? current : null);
  }, [quests]);
  const targets = new Map((readableQueryData(catalog)?.rows ?? []).map((quest) => [quest.id, quest]));
  function details(quest: Quest) {
    const row = targets.get(quest.id);
    return row?.code === quest.code ? row : undefined;
  }
  function npcLabel(quest: Quest) {
    return questNpcLabel(quest.npcs, details(quest)?.npcs, (model) => t("model", { id: String(model) }));
  }
  function monsterLabel(quest: Quest) {
    return targetLabel(details(quest)?.monsters ?? []);
  }
  const openedQuest = quests?.find((quest) => quest.id === viewing?.id && quest.code === viewing?.code) ?? null;
  const activityFresh = result.data?.fresh === true && !result.error;
  const scriptChoices = catalog.data?.script_choices;
  const editingQuest = activityFresh && editing && editing.scope === scope
    ? quests?.find((quest) => quest.id === editing.id && quest.code === editing.code) : undefined;
  const target = editingQuest ? details(editingQuest) : undefined;
  const review = editing?.kind === "review" && target ? editing : null;
  const picker = editing?.kind === "script" && target && target.automation?.has_script != null
    ? { targets: [target], chosen: editing.chosen } : null;
  const scriptSelection = review?.script?.kind === "local" ? review.script.id : undefined;
  const scriptChoice = scriptChoices?.find((choice) => choice.id === scriptSelection);

  function reviewQuest(target: QuestSelection | undefined, changes: Changes, script?: ScriptEdit) {
    if (scope !== null && activityFresh && !saved.blocked && target) {
      setEditing({ kind: "review", scope, id: target.id, code: target.code, changes, script });
    }
  }

  function confirm() {
    if (review && target && (!scriptSelection || scriptChoice) && submit([target], review.changes, review.script)) {
      setEditing(null);
    }
  }

  const searchLocale = activity?.search_locale;
  const matchesQuest = activeQuestMatcher(search, searchLocale);
  const visible = quests?.filter((quest) => (!status || questState(quest) === status)
    && matchesQuest(quest, details(quest)))
    .sort((a, b) => (order === "name" ? a.name.localeCompare(b.name, searchLocale ?? undefined) : 0) || a.id - b.id);

  return <div className="stack">
    <ActivityStatus result={result} />
    {activity?.at != null && (quests == null ? <section className="panel empty"><p>{t("noData")}</p></section>
      : quests.length === 0 ? <section className="panel empty"><p>{t("noActive")}</p></section>
      : <div className="data-card">
        <div className="data-card-toolbar">
          <div className="filter-search">
            <input type="search" aria-label={t("searchQuests")} value={search} placeholder={t("query")} onChange={(e) => setSearch(e.target.value)} />
          </div>
          <label>{t("state")} <select value={status} onChange={(e) => setStatus(e.target.value)}>
            <option value="">{t("states")}</option>
            {questStates.map((state) => <option key={state} value={state}>{t(state)}</option>)}
          </select></label>
          <label>{t("sort")} <select value={order} onChange={(e) => setOrder(e.target.value)}>
            <option value="name">{t("name")}</option><option value="id">{t("questId")}</option>
          </select></label>
        </div>
        {visible?.length ? <div className="table-scroll" role="region" tabIndex={0} aria-label={t("activeResults")}><table>
          <thead><tr><th scope="col">{t("state")}</th><th scope="col">{t("name")}</th><th scope="col">{t("npc")}</th><th scope="col">{t("monster")}</th>
            <th scope="col">{t("questId")}</th><th scope="col">{t("actions")}</th></tr></thead>
          <tbody>{visible.map((quest) => {
            const current = details(quest);
            const rowMenu = menu?.id === quest.id && menu.code === quest.code ? menu : null;
            const eligible = scope !== null && activityFresh && current?.automation != null ? current : undefined;
            const acceptsScript = scriptChoices != null && eligible?.automation?.has_script != null;
            const state = questState(quest);
            return <tr key={quest.id} onContextMenu={(event) => {
              event.preventDefault();
              setMenu({ id: quest.id, code: quest.code, anchor: event.target instanceof Element ? event.target : event.currentTarget });
            }}>
              <td><span className="badge" data-tone={state === "complete" ? "ok" : state === "objectivesComplete" ? "primary" : undefined}>{t(state)}</span></td>
              <th scope="row" title={quest.code ?? undefined}>{quest.name}</th>
              <td>{npcLabel(quest) || "—"}</td><td>{monsterLabel(quest) || "—"}</td><td>{quest.id}</td>
              <td><QuestRowMenu active quest={quest} open={rowMenu !== null} anchor={rowMenu?.anchor} onOpenChange={(open) => {
                if (open) setMenu({ id: quest.id, code: quest.code });
                else setMenu((previous) => previous?.id === quest.id && previous.code === quest.code ? null : previous);
              }} onView={() => setViewing({ id: quest.id, code: quest.code })} editable={canWrite} pending={saved.blocked}
                targets={eligible ? [eligible] : []} canPickScript={acceptsScript && Boolean(scriptChoices?.length)}
                canClearScript={acceptsScript && eligible?.automation?.has_script === true}
                onScript={() => {
                  if (scope !== null && eligible && acceptsScript) {
                    setEditing({ kind: "script", scope, id: eligible.id, code: eligible.code, chosen: "" });
                  }
                }} onClearScript={() => reviewQuest(eligible, {}, { kind: "clear" })}
                onFlag={(flag, value) => reviewQuest(eligible, { [flag]: value })} /></td>
            </tr>;
          })}</tbody>
        </table></div> : <p className="data-card-empty">{t("noActiveMatch")}</p>}
      </div>)}
    {review && target && editProfile !== null && <QuestChangeReview character={character} profile={editProfile}
      rows={[target]} changes={review.changes}
      scriptLabel={review.script?.kind === "clear" ? t("none") : scriptChoice?.label ?? (scriptSelection ? t("unavailable") : undefined)}
      blocked={saved.blocked || Boolean(review.script && !scriptChoices) || Boolean(scriptSelection && !scriptChoice)}
      confirm={confirm} close={() => setEditing(null)} />}
    {canWrite && <ProfileSaveFeedback save={saved} label={t("save")} />}
    <QuestDetails id={id} character={character} quest={openedQuest} npcModels={openedQuest?.npcs} objectives={openedQuest?.objectives}
      active activityScope={catalogScope} close={() => setViewing(null)} />
    <QuestScriptPicker picker={picker} choices={scriptChoices} blocked={saved.blocked}
      choose={(chosen) => { if (editing?.kind === "script") setEditing({ ...editing, chosen }); }}
      review={() => { if (picker) reviewQuest(target, {}, { kind: "local", id: picker.chosen }); }}
      close={() => setEditing((previous) => previous?.kind === "script" ? null : previous)} />
  </div>;
}

const petGroups = [
  { label: "attack", empty: "noAttack", section: "Attack pet", kinds: ["attack", "wolf"], inventory: null },
  { label: "transport", empty: "noTransport", section: null, kinds: ["transport", "horse"], inventory: "transport" },
  { label: "pickup", empty: "noPickup", section: null, kinds: ["pick"], inventory: "pickup_pet" },
  { label: "fellow", empty: "noFellow", section: "Fellow", kinds: ["fellow"], inventory: null },
  { label: "unknown", empty: "noUnknown", section: null, kinds: ["unknown"], inventory: null },
] as const;

function matchingPets(pets: Pet[] | null | undefined, kinds: readonly PetKind[]) {
  return pets?.filter((pet) => kinds.includes(pet.kind));
}

type CharacterPetsProps = { id: string; compact: true }
  | { id: string; compact?: false; character: Character; csrf: string; canWrite: boolean };

export function CharacterPets(props: CharacterPetsProps) {
  const { id, compact } = props;
  const t = useCopy(activityCopy);
  const locale = useLocale();
  const result = useActivity(id, "pets");
  const [selected, setSelected] = useCharacterTab(id, "pet");
  const group = petGroups.find((category) => category.label === selected) ?? petGroups[0];
  const activity = readableQueryData(result);
  const pets = activity?.observations?.pets;
  const reportedPresence = activity?.pet_presence;
  const pickupCargo = identifiablePetCargo(pets, "pick");
  const transportCargo = identifiablePetCargo(pets, "transport");
  const cargo = { pickup_pet: pickupCargo, transport: transportCargo };
  const loadCargo = group.inventory !== null && cargo[group.inventory];
  const cargoKind = group.inventory === "pickup_pet" ? "pick" : "transport";
  const showCargo = group.inventory !== null && pets?.some((pet) => pet.kind === cargoKind);
  const inventory = useCharacterContainers(id, compact ? pickupCargo || transportCargo : loadCargo, { includeCounts: !compact && loadCargo });
  const visible = matchingPets(pets, group.kinds);
  const containers = readableQueryData(inventory);
  const sample = group.inventory ? containers?.containers[group.inventory] : undefined;
  const presence = observedPetPresence(reportedPresence?.[group.label], pets, group.kinds);

  if (props.compact) return <section className="panel">
    <h2 className="card-label">{t("petAndTransport")}</h2>
    <ActivityStatus result={result} />
    <dl>{petGroups.slice(0, 4).map((category) => {
      const summons = matchingPets(pets, category.kinds);
      const stock = category.inventory && cargo[category.inventory]
        ? containers?.containers[category.inventory]?.contents : null;
      const names = summons?.map((pet) => petLabels(pet, locale).name);
      const observed = observedPetPresence(reportedPresence?.[category.label], pets, category.kinds);
      const state = names?.length ? new Intl.ListFormat(locale).format(names)
        : t(observed === false ? "notSummoned" : pets ? "summonUnknown" : "unavailable");
      return <div key={category.label}><dt>{t(category.label)}</dt>
        <dd>{state}{stock && <> · {t("slots", {
          used: stock.items.length.toLocaleString(locale), total: display(stock.size, locale),
        })}</>}</dd></div>;
    })}</dl>
    <Link to="/characters/$id" params={{ id }} search={{ panel: "pet" }}>{t("openPets")}</Link>
  </section>;

  const settingsSection = group.section;
  const statusCard = (
    <section className="panel">
      <h2 className="card-label">{t(group.label)}</h2>
      <ActivityStatus result={result} />
      {group.label === "fellow" && <p className="muted">{t("fellowClientless")}</p>}
      {activity?.at != null && (visible == null ? <p>{t("noPetReport")}</p>
        : visible.length === 0 ? <p>{t(presence === null ? "petTypeUncertain" : group.empty)}</p>
        : <ul className="divided-list">{visible.map((pet, index) => {
          const labels = petLabels(pet, locale);
          return <li key={`${pet.kind}:${pet.model ?? ""}:${pet.name || pet.code || ""}:${index}`}>
            <strong dir="auto">{labels.name}</strong>
            {labels.model && <small className="muted"> · {labels.model}</small>}
            {pet.level != null && <> · {t("level", { level: pet.level.toLocaleString(locale) })}</>}
            {pet.hp != null && <> · {t("health", {
              value: pet.hp_max == null ? display(pet.hp, locale) : `${display(pet.hp, locale)} / ${display(pet.hp_max, locale)}`,
            })}</>}
            {(pet.kind === "horse" || pet.kind === "transport" || pet.kind === "fellow") && pet.mounted != null
              && <> · {t(pet.mounted ? "mounted" : "dismounted")}</>}
          </li>;
        })}</ul>)}
    </section>
  );

  return <div className="stack">
    <div className="segmented" role="group" aria-label={t("petType")}>
      {petGroups.map((category) => (category.label !== "unknown" || selected === "unknown" || matchingPets(pets, category.kinds)?.length)
        ? <Button key={category.label} type="button" variant="ghost"
          aria-pressed={selected === category.label} onClick={() => setSelected(category.label)}>{t(category.label)}</Button> : null)}
    </div>
    {settingsSection ? (
      <div className="workspace-main-side">
        <SavedProfileSettings id={id} character={props.character} csrf={props.csrf} canWrite={props.canWrite} panel="pet"
          section={settingsSection} visible />
        {statusCard}
      </div>
    ) : (
      <div className="stack">
        {statusCard}
        {group.inventory && showCargo && (
          !loadCargo ? <section className="panel empty"><p>{t("missingInventory")}</p></section>
            : !containers && inventory.error ? <p role="alert"><RequestErrorText error={inventory.error} /></p>
            : !sample ? <section className="panel empty"><p>{t("awaitingInventory")}</p></section>
            : sample.contents == null ? <section className="panel empty"><p>{t("missingInventory")}</p></section>
            : <div className="sro-inventory-workspace">
              <div className="panel sro-inventory-stage">
                <SlotGrid
                  kind={group.inventory}
                  items={sample.contents.items}
                  size={sample.contents.size}
                  characterId={Number(id)}
                />
              </div>
              <ItemCountSummary items={sample.contents.items} groups={containers?.counts?.[group.inventory]?.groups}
                characterId={Number(id)} source={group.inventory} />
            </div>
        )}
      </div>
    )}
  </div>;
}
