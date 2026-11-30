import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { ActivityStatus, useActivity, type AutoMastery } from "./character-activity";
import { Button } from "./components/ui/button";
import { api, post, type Character } from "./lib/api";
import { display } from "./measurements";
import { profileLabel } from "./native-selection";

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

function MasteryEditor({ settings, masteries, skills, disabled, profile, save }: {
  settings: AutoMastery; masteries: string[]; skills: string[]; disabled: boolean;
  profile: string; save: (values: AutoMastery) => void;
}) {
  const [draft, setDraft] = useState(settings);
  const [confirm, setConfirm] = useState(false);
  const equal = draft.gap === settings.gap && JSON.stringify([draft.masteries, draft.skills])
    === JSON.stringify([settings.masteries, settings.skills]);
  const duplicate = new Set(draft.masteries).size !== draft.masteries.length || new Set(draft.skills).size !== draft.skills.length;
  const allowed = !disabled && !equal && !duplicate;
  function update(next: AutoMastery) { setDraft(next); setConfirm(false); }
  return <>
    <label>Gap <select value={draft.gap} disabled={disabled} onChange={(e) => update({ ...draft, gap: Number(e.target.value) })}>
      {Array.from({ length: 10 }, (_, n) => <option key={n}>{n}</option>)}
    </select></label>
    <OrderedSettings title="Auto masteries" rows={draft.masteries} options={masteries} disabled={disabled}
      save={(rows) => update({ ...draft, masteries: rows })} />
    <OrderedSettings title="Auto skills" rows={draft.skills} options={skills} disabled={disabled}
      save={(rows) => update({ ...draft, skills: rows })} />
    {duplicate && <p role="status">Remove duplicate entries before saving.</p>}
    <div className="actions">
      {confirm ? <>
        <p role="status">Save these settings and reload {profileLabel(profile)} in phBot?</p>
        <Button disabled={!allowed} onClick={() => { setConfirm(false); save(draft); }}>Confirm save</Button>
        <Button variant="outline" onClick={() => setConfirm(false)}>Cancel</Button>
      </> : <Button disabled={!allowed} onClick={() => setConfirm(true)}>Review changes</Button>}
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
  const [tab, setTab] = useState<"learned" | "catalog">("learned");
  const [search, setSearch] = useState("");
  const [last, setLast] = useState<string | null>(null);
  const [attempt, setAttempt] = useState<Update | null>(null);
  const client = useQueryClient();
  const path = `/api/characters/${encodeURIComponent(id)}/commands`;
  const commands = useQuery({
    queryKey: ["commands", id], enabled: canWrite && last !== null, meta: { characterAccess: true },
    queryFn: () => api<{ commands: { id: string; status: string }[] }>(path),
    refetchInterval: (query) => query.state.data?.commands.some((cmd) => cmd.id === last && ["queued", "dispatched"].includes(cmd.status)) ? 1500 : 10000,
  });
  const write = useMutation({
    mutationFn: (request: Update) => post<{ id: string }>(path, csrf, request),
    onSuccess: ({ id: command }) => {
      setLast(command);
      setAttempt(null);
      void client.invalidateQueries({ queryKey: ["commands", id] });
    },
  });
  const status = commands.data?.commands.find((cmd) => cmd.id === last)?.status;
  const disciplines = snapshot?.disciplines ?? [];
  const disciplineName = (value: number | null) => disciplines.find((row) => row.id === value)?.name ?? "—";
  const matches = (name: string, mastery: number | null) => (!school || String(mastery) === school)
    && name.toLocaleLowerCase().includes(search.trim().toLocaleLowerCase());
  const learned = snapshot?.skills?.filter((row) => matches(row.name, row.mastery));
  const books = snapshot?.catalog?.filter((row) => matches(row.name, row.mastery));
  const revision = snapshot?.edit_revision;
  const profile = snapshot?.profile;
  const writable = canWrite && character.online && profile != null && profile === character.profile
    && revision != null && revision === character.mastery_edit_revision;
  const pending = write.isPending || status === "queued" || status === "dispatched";

  return <div className="stack">
    <section className="panel">
      <h2>Masteries</h2>
      <ActivityStatus result={result} />
      {disciplines.length > 0 && <dl>{disciplines.map((row) => <div key={row.id}>
        <dt>{row.name}{row.category ? ` · ${row.category}` : ""}</dt>
        <dd>{row.level == null ? "Level unavailable" : `Level ${row.level}`}{snapshot?.auto?.masteries.includes(row.name) && " · Auto"}</dd>
      </div>)}</dl>}
      {snapshot?.disciplines == null && character.masteries != null && <p>{display(character.masteries)}</p>}
      <dl>
        <div><dt>Weapon</dt><dd>{display(character.weapon)}</dd></div>
        <div><dt>Shield</dt><dd>{display(character.shield)}</dd></div>
        <div><dt>Lowest durability</dt><dd>{display(character.durability)}</dd></div>
        <div><dt>Active buffs</dt><dd>{display(character.buffs)}</dd></div>
      </dl>
    </section>
    <section className="panel">
      <h2>Skills</h2>
      <div className="actions">
        <Button aria-pressed={tab === "learned"} variant={tab === "learned" ? "default" : "outline"} onClick={() => setTab("learned")}>Learned</Button>
        <Button aria-pressed={tab === "catalog"} variant={tab === "catalog" ? "default" : "outline"} onClick={() => setTab("catalog")}>Catalog</Button>
        <label>Mastery <select value={school} onChange={(e) => setSchool(e.target.value)}>
          <option value="">All masteries</option>{disciplines.map((row) => <option key={row.id} value={row.id}>{row.name}</option>)}
        </select></label>
        <label>Search skills <input value={search} onChange={(e) => setSearch(e.target.value)} /></label>
      </div>
      {tab === "learned" ? learned == null ? <p>Learned skills are unavailable for this report.</p>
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
    <section className="panel stack">
      <h2>Auto leveling</h2>
      {profile != null && <p>Active profile · {profileLabel(profile)}</p>}
      {snapshot?.auto == null ? <p>Saved auto leveling settings are unavailable.</p>
        : writable && profile != null && revision != null ? <MasteryEditor key={revision} settings={snapshot.auto} profile={profile}
          masteries={[...new Set(disciplines.map((row) => row.name))].sort()}
          skills={[...new Set([...(snapshot.skills ?? []), ...(snapshot.catalog ?? [])].map((row) => row.name))].sort()}
          disabled={pending} save={(settings) => {
            const request: Update = { action: "set_auto_mastery", request_id: crypto.randomUUID(),
              parameters: { profile, expected_revision: revision, settings } };
            setAttempt(request);
            write.mutate(request);
          }} />
        : <dl><div><dt>Gap</dt><dd>{snapshot.auto.gap}</dd></div>
          <div><dt>Auto masteries</dt><dd>{snapshot.auto.masteries.join(", ") || "None configured"}</dd></div>
          <div><dt>Auto skills</dt><dd>{snapshot.auto.skills.join(", ") || "None configured"}</dd></div></dl>}
      {canWrite && write.error && <><p role="alert">{write.error.message}</p>
        {attempt && <Button variant="outline" disabled={pending || !character.online} onClick={() => write.mutate(attempt)}>Retry same request</Button>}</>}
      {status && <p role="status">Auto leveling save · {status}</p>}
    </section>
  </div>;
}
