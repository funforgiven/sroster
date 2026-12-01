import { useEffect, useRef, useState } from "react";
import { useQueryClient } from "@tanstack/react-query";
import { ActivityStatus, useActivity, type AutoMastery } from "./character-activity";
import { Button } from "./components/ui/button";
import type { Character } from "./lib/api";
import { MasteryTree } from "./mastery-tree";
import { display } from "./measurements";
import { profileLabel } from "./native-selection";
import { ProfileSaveFeedback, useProfileSave } from "./profile-settings";

type Update = {
  action: "set_auto_mastery";
  request_id: string;
  parameters: { profile: string; expected_revision: string; settings: AutoMastery };
};

function OrderedSettings({ title, rows, options, disabled, save }: {
  title: string; rows: string[]; options: string[]; disabled: boolean; save: (values: string[]) => void;
}) {
  const [selected, setSelected] = useState("");
  const choices = options.filter((name) => !rows.includes(name));
  function move(index: number, delta: number) {
    const other = index + delta;
    if (other < 0 || other >= rows.length) return;
    const ordered = [...rows];
    [ordered[index], ordered[other]] = [ordered[other], ordered[index]];
    save(ordered);
  }
  return <section>
    <h3>{title}</h3>
    {rows.length ? <ol>{rows.map((name, index) => <li key={`${name}:${index}`}>
      <div className="actions">
        <span>{name}</span>
        <Button type="button" size="sm" variant="outline" aria-label={`Move ${name} up`} disabled={disabled || index === 0} onClick={() => move(index, -1)}>Up</Button>
        <Button type="button" size="sm" variant="outline" aria-label={`Move ${name} down`} disabled={disabled || index === rows.length - 1} onClick={() => move(index, 1)}>Down</Button>
        <Button type="button" size="sm" variant="outline" aria-label={`Remove ${name}`} disabled={disabled} onClick={() => save(rows.filter((_, i) => i !== index))}>Remove</Button>
      </div>
    </li>)}</ol> : <p>No entries configured.</p>}
    <div className="actions">
      <label>Add to {title.toLowerCase()} <select value={choices.includes(selected) ? selected : ""}
        disabled={disabled || !choices.length} onChange={(event) => setSelected(event.target.value)}>
        <option value="">Choose an entry</option>
        {choices.map((name) => <option key={name} value={name}>{name}</option>)}
      </select></label>
      <Button type="button" variant="outline" disabled={disabled || !choices.includes(selected)} onClick={() => {
        save([...rows, selected]);
        setSelected("");
      }}>Add</Button>
      <Button type="button" variant="outline" disabled={disabled || !rows.length} onClick={() => save([])}>Clear list</Button>
    </div>
  </section>;
}

function MasteryEditor({ settings, draft, confirming, masteries, skills, disabled, profile, update, save }: {
  settings: AutoMastery; draft: AutoMastery; confirming: boolean; masteries: string[]; skills: string[]; disabled: boolean;
  profile: string; update: (next: AutoMastery, review?: boolean) => void; save: (values: AutoMastery) => void;
}) {
  const equal = draft.gap === settings.gap && JSON.stringify([draft.masteries, draft.skills])
    === JSON.stringify([settings.masteries, settings.skills]);
  const duplicate = new Set(draft.masteries).size !== draft.masteries.length || new Set(draft.skills).size !== draft.skills.length;
  const tooMany = draft.masteries.length > 32 || draft.skills.length > 256;
  const allowed = !disabled && !equal && !duplicate && !tooMany;
  const reviewTitle = useRef<HTMLHeadingElement>(null);
  useEffect(() => { if (confirming) reviewTitle.current?.focus(); }, [confirming]);
  return <>
    <label>Gap <select value={draft.gap} disabled={disabled} onChange={(e) => update({ ...draft, gap: Number(e.target.value) })}>
      {Array.from({ length: 10 }, (_, n) => <option key={n}>{n}</option>)}
    </select></label>
    <OrderedSettings title="Auto masteries" rows={draft.masteries} options={masteries} disabled={disabled}
      save={(rows) => update({ ...draft, masteries: rows })} />
    <OrderedSettings title="Auto skills" rows={draft.skills} options={skills} disabled={disabled}
      save={(rows) => update({ ...draft, skills: rows })} />
    {duplicate && <p role="status">Remove duplicate entries before saving.</p>}
    {tooMany && <p role="status">Choose up to 32 masteries and 256 skill names.</p>}
    {confirming && <section aria-label="Review auto leveling">
      <h3 ref={reviewTitle} tabIndex={-1}>Review auto leveling</h3>
      <p>Save these settings and reload {profileLabel(profile)} in phBot.</p>
      {draft.gap !== settings.gap && <p>Gap {settings.gap} → {draft.gap}</p>}
      {(["masteries", "skills"] as const).map((field) => JSON.stringify(settings[field]) === JSON.stringify(draft[field]) ? null
        : <dl key={field}>
          <dt>Auto {field} before</dt><dd>{settings[field].join(", ") || "None configured"}</dd>
          <dt>Auto {field} after</dt><dd>{draft[field].join(", ") || "None configured"}</dd>
        </dl>)}
    </section>}
    <div className="actions">
      {confirming ? <>
        <Button disabled={!allowed} onClick={() => save(draft)}>Confirm save</Button>
        <Button variant="outline" onClick={() => update(draft)}>Cancel review</Button>
      </> : <Button disabled={!allowed} onClick={() => update(draft, true)}>Review changes</Button>}
      <Button variant="outline" disabled={equal || disabled} onClick={() => update(settings)}>Discard changes</Button>
    </div>
  </>;
}

export default function CharacterMasteries({ id, character, csrf, canWrite }: {
  id: string; character: Character; csrf: string; canWrite: boolean;
}) {
  const result = useActivity(id);
  const snapshot = result.error ? null : result.data?.observations?.mastery;
  const [school, setSchool] = useState("");
  const [tab, setTab] = useState<"tree" | "learned" | "catalog">("tree");
  const [search, setSearch] = useState("");
  const [edit, setEdit] = useState<{ scope: string; settings: AutoMastery; review: boolean } | null>(null);
  const client = useQueryClient();
  const save = useProfileSave<Update>(id, csrf, canWrite);
  useEffect(() => {
    if (save.status === "done") {
      setEdit(null);
      void client.invalidateQueries({ queryKey: ["character-activity", id] });
    }
  }, [client, id, save.status]);
  const disciplines = snapshot?.disciplines ?? [];
  const disciplineName = (value: number | null) => disciplines.find((row) => row.id === value)?.name ?? "—";
  const matches = (name: string, mastery: number | null) => (!school || String(mastery) === school)
    && name.toLocaleLowerCase().includes(search.trim().toLocaleLowerCase());
  const learned = snapshot?.skills?.filter((row) => matches(row.name, row.mastery));
  const books = snapshot?.catalog?.filter((row) => matches(row.name, row.mastery));
  const revision = snapshot?.edit_revision;
  const profile = snapshot?.profile;
  const writable = canWrite && Boolean(csrf) && character.online && result.data?.fresh === true && profile != null && profile === character.profile
    && revision != null && revision === character.mastery_edit_revision;
  const scope = writable && snapshot?.auto ? JSON.stringify([id, profile, revision]) : null;
  const activeEdit = edit?.scope === scope ? edit : null;
  const draft = activeEdit?.settings ?? snapshot?.auto ?? null;

  function update(settings: AutoMastery, review = false) {
    if (scope !== null && !save.blocked) setEdit({ scope, settings, review });
  }

  const maxMastery = Math.max(character.level || 1, ...disciplines.map((d) => d.level ?? 0));
  return <div className="stack">
    <ActivityStatus result={result} />
    {disciplines.length > 0 ? (
      <div className="card-grid" aria-label="Masteries">
        {disciplines.map((row) => {
          const autoOn = snapshot?.auto?.masteries.includes(row.name);
          const pct = row.level != null ? Math.max(0, Math.min(100, (row.level / maxMastery) * 100)) : 0;
          return (
            <section className="panel mastery-card" key={row.id}>
              <div className="row">
                <strong>{row.name}</strong>
                <span className="badge" data-tone={row.level && row.level >= character.level ? "ok" : undefined}>
                  {row.level == null ? "—" : `Lv ${row.level}`}
                </span>
              </div>
              <div className="vital-bar" data-vital="xp" aria-hidden="true">
                <span style={{ width: `${pct}%` }} />
              </div>
              <small className="muted">
                {row.category ? `${row.category} · ` : ""}Auto level up: {autoOn ? "on" : "off"}
              </small>
            </section>
          );
        })}
      </div>
    ) : snapshot?.disciplines == null && character.masteries != null && (
      <section className="panel">
        <h2 className="card-label">Masteries</h2>
        <p>{display(character.masteries)}</p>
      </section>
    )}
    <div className="workspace-main-side">
      <section className="panel stack">
        <div className="row">
          <h2>Skills</h2>
          <div className="segmented" role="group" aria-label="Skill views">
            <Button type="button" size="sm" aria-pressed={tab === "tree"} variant={tab === "tree" ? "default" : "outline"} onClick={() => setTab("tree")}>Tree</Button>
            <Button type="button" size="sm" aria-pressed={tab === "learned"} variant={tab === "learned" ? "default" : "outline"} onClick={() => setTab("learned")}>Learned</Button>
            <Button type="button" size="sm" aria-pressed={tab === "catalog"} variant={tab === "catalog" ? "default" : "outline"} onClick={() => setTab("catalog")}>Catalog</Button>
          </div>
        </div>
        <div className="filter-bar">
          <div className="filter-search">
            <input type="search" aria-label="Search skills" placeholder="Search skills…" value={search} onChange={(e) => setSearch(e.target.value)} />
          </div>
          <label>Mastery <select value={school} onChange={(e) => setSchool(e.target.value)}>
            <option value="">All masteries</option>{disciplines.map((row) => <option key={row.id} value={row.id}>{row.name}</option>)}
          </select></label>
        </div>
        {tab === "tree" ? snapshot ? <MasteryTree snapshot={snapshot} listed={draft} blocked={save.blocked}
          school={school} search={search} change={scope !== null ? (next) => update(next, true) : undefined} />
          : <p>Mastery observations are unavailable.</p>
          : tab === "learned" ? learned == null ? <p>Learned skills are unavailable for this report.</p>
          : learned.length ? <div className="table-scroll"><table>
            <thead><tr><th>Skill</th><th>Mastery</th><th>Level</th><th>State</th></tr></thead>
            <tbody>{learned.map((row) => <tr key={row.id}>
              <th scope="row">{row.name}{snapshot?.auto?.skills.includes(row.name) && " · Auto"}</th><td>{disciplineName(row.mastery)}</td>
              <td>{row.level ?? "—"}</td><td>{row.active ? "Active" : row.can_cast === true ? "Can cast" : row.can_cast === false ? "Unavailable" : "—"}</td>
            </tr>)}</tbody>
          </table></div> : <p>No matching learned skills.</p>
          : books == null ? <p>A matching phBot catalog is unavailable for this report.</p>
          : books.length ? <div className="table-scroll"><table>
            <thead><tr><th>Skill book</th><th>Mastery</th><th>Series</th><th>Required level</th></tr></thead>
            <tbody>{books.map((row) => <tr key={`${row.mastery}:${row.id}`}>
              <th scope="row">{row.name}{snapshot?.auto?.skills.includes(row.name) && " · Auto"}</th><td>{disciplineName(row.mastery)}</td>
              <td>{row.series ?? "—"}</td><td>{row.required_level}</td>
            </tr>)}</tbody>
          </table></div> : <p>No matching skill books.</p>}
      </section>
      <div className="stack">
        <section className="panel stack">
          <h2 className="card-label">Auto leveling</h2>
          {profile != null && <small className="muted">Active profile · {profileLabel(profile)}</small>}
          {snapshot?.auto == null ? <p>Saved auto leveling settings are unavailable.</p>
            : writable && profile != null && revision != null && draft ? <MasteryEditor key={revision}
              settings={snapshot.auto} draft={draft} confirming={activeEdit?.review === true} profile={profile}
              masteries={[...new Set(disciplines.map((row) => row.name))].sort()}
              skills={[...new Set([...(snapshot.skills ?? []), ...(snapshot.catalog ?? [])].map((row) => row.name))].sort()}
              disabled={save.blocked} update={update} save={(settings) => {
                save.submit({ action: "set_auto_mastery", request_id: crypto.randomUUID(),
                  parameters: { profile, expected_revision: revision, settings } });
                setEdit((current) => current && { ...current, review: false });
              }} />
            : <dl><div><dt>Gap</dt><dd>{snapshot.auto.gap}</dd></div>
              <div><dt>Auto masteries</dt><dd>{snapshot.auto.masteries.join(", ") || "None configured"}</dd></div>
              <div><dt>Auto skills</dt><dd>{snapshot.auto.skills.join(", ") || "None configured"}</dd></div></dl>}
          {canWrite && <ProfileSaveFeedback save={save} label="Auto leveling save" />}
        </section>
        <section className="panel">
          <h2 className="card-label">Equipment and buffs</h2>
          <dl>
            <div><dt>Weapon</dt><dd>{display(character.weapon)}</dd></div>
            <div><dt>Shield</dt><dd>{display(character.shield)}</dd></div>
            <div><dt>Lowest durability</dt><dd>{display(character.durability)}</dd></div>
            <div><dt>Active buffs</dt><dd>{display(character.buffs)}</dd></div>
          </dl>
        </section>
      </div>
    </div>
  </div>;
}
