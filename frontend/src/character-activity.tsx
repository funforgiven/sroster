import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { Button } from "./components/ui/button";
import { api, type Character } from "./lib/api";
import { display, useCharacterContainers } from "./measurements";
import { ItemCountSummary, SlotGrid } from "./inventory-grid";
import { ProfileSaveFeedback, SavedProfileSettings } from "./profile-settings";
import {
  AllQuests, QuestChangeReview, QuestDetails, QuestRowMenu, QuestScriptPicker, targetLabel, useQuestCatalog, useQuestRuleSave,
  type Changes, type QuestEditorProps, type QuestSelection, type ScriptEdit,
} from "./quest-catalog";
import { RequestErrorText } from "./request-error-text";

type Quest = {
  id: number;
  name: string;
  code: string | null;
  npcs: { model: number; name: string | null }[];
  objectives_completed: boolean | null;
  completed: boolean | null;
};
type PetKind = "attack" | "wolf" | "transport" | "horse" | "pick" | "fellow" | "unknown";
type Pet = {
  kind: PetKind;
  name: string | null;
  code: string | null;
  model: number | null;
  hp: number | null;
  hp_max: number | null;
  level: number | null;
  mounted: boolean | null;
};
type ShopItem = { page: number; slot: number; model: number; name: string };
type TownShops = { shops: { model: number; name: string; items: ShopItem[] }[]; limited: boolean };
type Activity = {
  at: number | null;
  fresh: boolean;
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

export function useActivity(id: string) {
  return useQuery({
    queryKey: ["character-activity", id],
    meta: { characterAccess: true },
    queryFn: () => api<Activity>(`/api/characters/${encodeURIComponent(id)}/activity`),
    refetchInterval: 10000,
  });
}

export function ActivityStatus({ result }: { result: ReturnType<typeof useActivity> }) {
  if (result.error) return <p role="alert"><RequestErrorText error={result.error} /></p>;
  if (result.isPending) return <p role="status">Loading character activity…</p>;
  const frame = result.data;
  if (frame?.at == null) return <p>Waiting for a report from this character.</p>;
  const at = new Date(frame.at * 1000);
  return <p className="muted">{frame.fresh ? "Observed" : "Last observed · stale"}{" "}
    <time dateTime={at.toISOString()}>{at.toLocaleString()}</time></p>;
}

const questStates = ["Incomplete", "Objectives complete", "Complete", "State unavailable"] as const;
function questState(quest: Quest) {
  if (quest.completed === true) return questStates[2];
  if (quest.objectives_completed === true) return questStates[1];
  if (quest.objectives_completed === false && quest.completed === false) return questStates[0];
  return questStates[3];
}

const questViews = ["Active", "All", "Options"] as const;

export function CharacterQuests({ id, character, csrf, canWrite }: QuestEditorProps) {
  const [view, setView] = useState<(typeof questViews)[number]>("Active");
  return <div className="stack">
    <div className="segmented" role="group" aria-label="Quest views">
      {questViews.map((name) => <Button key={name} type="button"
        variant={view === name ? "default" : "outline"} aria-pressed={view === name}
        onClick={() => setView(name)}>{name}</Button>)}
    </div>
    {view === "Active" && <ActiveQuests id={id} character={character} csrf={csrf} canWrite={canWrite} />}
    {view === "All" && <AllQuests id={id} character={character} csrf={csrf} canWrite={canWrite} />}
    <SavedProfileSettings id={id} character={character} csrf={csrf} canWrite={canWrite} panel="quest_options"
      section="Options" visible={view === "Options"} />
  </div>;
}

type ActiveQuestEdit = { scope: string; id: number; code: string } & (
  { kind: "script"; chosen: string } | { kind: "review"; changes: Changes; script?: ScriptEdit }
);

function ActiveQuests({ id, character, csrf, canWrite }: QuestEditorProps) {
  const result = useActivity(id);
  const catalog = useQuestCatalog(id, { active: "true", limit: "128" }, character);
  const { saved, editProfile, scope, submit } = useQuestRuleSave({ id, character, csrf, canWrite }, catalog);
  const [search, setSearch] = useState("");
  const [status, setStatus] = useState("");
  const [order, setOrder] = useState("name");
  const [menu, setMenu] = useState<{ id: number; anchor?: Element } | null>(null);
  const [viewing, setViewing] = useState<{ id: number; code: string | null } | null>(null);
  const [editing, setEditing] = useState<ActiveQuestEdit | null>(null);
  const quests = result.error ? null : result.data?.observations?.quests;
  const targets = new Map((catalog.error ? [] : catalog.data?.rows ?? []).map((quest) => [quest.id, quest]));
  function details(quest: Quest) {
    const row = targets.get(quest.id);
    return row?.code === quest.code ? row : undefined;
  }
  function npcLabel(quest: Quest) {
    return quest.npcs.some((npc) => npc.name) || !details(quest)?.npcs.length
      ? quest.npcs.map((npc) => npc.name ?? `Model ${npc.model}`).join(", ")
      : targetLabel(details(quest)?.npcs ?? []);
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

  const term = search.trim().toLocaleLowerCase();
  const visible = quests?.filter((quest) => (!status || questState(quest) === status)
    && (!term || [quest.name, quest.code, String(quest.id), npcLabel(quest), monsterLabel(quest),
      ...quest.npcs.map((npc) => String(npc.model))]
      .some((value) => value?.toLocaleLowerCase().includes(term))))
    .sort((a, b) => (order === "name" ? a.name.localeCompare(b.name) : 0) || a.id - b.id);

  return <div className="stack">
    <ActivityStatus result={result} />
    {!result.error && result.data?.at != null && (quests == null ? <section className="panel empty"><p>Quest data is unavailable for this report.</p></section>
      : quests.length === 0 ? <section className="panel empty"><p>No active quests reported.</p></section>
      : <div className="data-card">
        <div className="data-card-toolbar">
          <div className="filter-search">
            <input type="search" aria-label="Search quests" value={search} placeholder="Search name, NPC, monster or ID…" onChange={(e) => setSearch(e.target.value)} />
          </div>
          <label>State <select value={status} onChange={(e) => setStatus(e.target.value)}>
            <option value="">All states</option>
            {questStates.map((state) => <option key={state}>{state}</option>)}
          </select></label>
          <label>Sort <select value={order} onChange={(e) => setOrder(e.target.value)}>
            <option value="name">Name</option><option value="id">Quest ID</option>
          </select></label>
        </div>
        {visible?.length ? <div className="table-scroll"><table>
          <thead><tr><th scope="col">State</th><th scope="col">Name</th><th scope="col">NPC</th><th scope="col">Monster</th>
            <th scope="col">Quest ID</th><th scope="col">Actions</th></tr></thead>
          <tbody>{visible.map((quest) => {
            const current = details(quest);
            const rowMenu = menu?.id === quest.id ? menu : null;
            const eligible = scope !== null && activityFresh && current?.automation != null ? current : undefined;
            const acceptsScript = scriptChoices != null && eligible?.automation?.has_script != null;
            const state = questState(quest);
            return <tr key={quest.id} onContextMenu={(event) => {
              event.preventDefault();
              setMenu({ id: quest.id, anchor: event.target instanceof Element ? event.target : event.currentTarget });
            }}>
              <td><span className="badge" data-tone={state === "Complete" ? "ok" : state === "Objectives complete" ? "primary" : undefined}>{state}</span></td>
              <th scope="row">{quest.name}</th>
              <td>{npcLabel(quest) || "—"}</td><td>{monsterLabel(quest) || "—"}</td><td>{quest.id}</td>
              <td><QuestRowMenu active quest={quest} open={rowMenu !== null} anchor={rowMenu?.anchor} onOpenChange={(open) => {
                if (open) setMenu({ id: quest.id });
                else setMenu((previous) => previous?.id === quest.id ? null : previous);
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
        </table></div> : <p className="data-card-empty">No matching active quests.</p>}
      </div>)}
    {review && target && editProfile !== null && <QuestChangeReview character={character} profile={editProfile}
      rows={[target]} changes={review.changes}
      scriptLabel={review.script?.kind === "clear" ? "None" : scriptChoice?.label ?? (scriptSelection ? "Unavailable" : undefined)}
      blocked={saved.blocked || Boolean(scriptSelection && !scriptChoice)} confirm={confirm} close={() => setEditing(null)} />}
    {canWrite && <ProfileSaveFeedback save={saved} label="Quest rule save" />}
    <QuestDetails id={id} character={character} quest={openedQuest} active close={() => setViewing(null)} />
    <QuestScriptPicker picker={picker} choices={scriptChoices} blocked={saved.blocked}
      choose={(chosen) => { if (editing?.kind === "script") setEditing({ ...editing, chosen }); }}
      review={() => { if (picker) reviewQuest(target, {}, { kind: "local", id: picker.chosen }); }}
      close={() => setEditing((previous) => previous?.kind === "script" ? null : previous)} />
  </div>;
}

const petGroups = [
  { label: "Attack pet", kinds: ["attack", "wolf"], inventory: null },
  { label: "Transport", kinds: ["transport", "horse"], inventory: "transport" },
  { label: "Pickup pet", kinds: ["pick"], inventory: "pickup_pet" },
  { label: "Fellow", kinds: ["fellow"], inventory: null },
  { label: "Unidentified", kinds: ["unknown"], inventory: null },
] as const satisfies readonly { label: string; kinds: readonly PetKind[]; inventory: "pickup_pet" | "transport" | null }[];

function petName(pet: Pet) { return pet.name || pet.code || "Unnamed pet"; }

function matchingPets(pets: Pet[] | null | undefined, kinds: readonly PetKind[]) {
  return pets?.filter((pet) => kinds.includes(pet.kind));
}

type CharacterPetsProps = { id: string; compact: true }
  | { id: string; compact?: false; character: Character; csrf: string; canWrite: boolean };

export function CharacterPets(props: CharacterPetsProps) {
  const { id, compact } = props;
  const result = useActivity(id);
  const [selected, setSelected] = useState(0);
  const group = petGroups[selected];
  const inventory = useCharacterContainers(id, compact || group.inventory !== null);
  const pets = result.error ? null : result.data?.observations?.pets;
  const visible = matchingPets(pets, group.kinds);
  const sample = group.inventory && !inventory.error ? inventory.data?.containers[group.inventory] : undefined;

  if (props.compact) return <section className="panel">
    <h2 className="card-label">Pet and transport</h2>
    <ActivityStatus result={result} />
    <dl>{petGroups.slice(0, 4).map((category) => {
      const summons = matchingPets(pets, category.kinds);
      const stock = category.inventory && !inventory.error ? inventory.data?.containers[category.inventory]?.contents : null;
      const state = summons ? (summons.map(petName).join(", ") || "Not summoned") : "Unavailable";
      return <div key={category.label}><dt>{category.label}</dt>
        <dd>{state}{stock && ` · ${stock.items.length} / ${stock.size} slots`}</dd></div>;
    })}</dl>
    <Link to="/characters/$id" params={{ id }} search={{ panel: "pet" }}>Open pets</Link>
  </section>;

  const settingsSection = group.label === "Attack pet" || group.label === "Fellow" ? group.label : undefined;
  const statusCard = (
    <section className="panel">
      <h2 className="card-label">{group.label}</h2>
      <ActivityStatus result={result} />
      {group.label === "Fellow" && <p className="muted">Fellow skills cast only in clientless mode.</p>}
      {!result.error && result.data?.at != null && (visible == null ? <p>Pet data is unavailable for this report.</p>
        : visible.length === 0 ? <p>No {group.label.toLowerCase()} summoned.</p>
        : <ul className="divided-list">{visible.map((pet, index) => <li key={`${pet.kind}:${pet.model ?? ""}:${petName(pet)}:${index}`}>
          <strong>{petName(pet)}</strong>
          {pet.level != null && ` · Lv ${pet.level}`}
          {pet.hp != null && ` · HP ${display(pet.hp)}${pet.hp_max != null ? ` / ${display(pet.hp_max)}` : ""}`}
          {(pet.kind === "horse" || pet.kind === "transport" || pet.kind === "fellow") && pet.mounted != null
            && ` · ${pet.mounted ? "Mounted" : "Dismounted"}`}
        </li>)}</ul>)}
    </section>
  );

  return <div className="stack">
    <div className="segmented" role="group" aria-label="Pet type">
      {petGroups.map((category, index) => (index < 4 || selected === index || matchingPets(pets, category.kinds)?.length)
        ? <Button key={category.label} type="button" variant={selected === index ? "default" : "outline"}
          aria-pressed={selected === index} onClick={() => setSelected(index)}>{category.label}</Button> : null)}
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
        {group.inventory && (
          inventory.error ? <p role="alert"><RequestErrorText error={inventory.error} /></p>
            : !sample ? <section className="panel empty"><p>Waiting for an inventory report.</p></section>
            : sample.contents == null ? <section className="panel empty"><p>Inventory is unavailable in phBot.</p></section>
            : <div className="sro-inventory-workspace">
              <div className="panel sro-inventory-stage">
                <SlotGrid
                  kind={group.inventory}
                  items={sample.contents.items}
                  size={sample.contents.size}
                  characterId={Number(id)}
                />
              </div>
              <ItemCountSummary items={sample.contents.items} characterId={Number(id)} source={group.inventory} />
            </div>
        )}
      </div>
    )}
  </div>;
}
