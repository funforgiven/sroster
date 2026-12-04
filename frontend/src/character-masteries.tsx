import { useEffect, useRef, useState } from "react";
import { useCharacterTab } from "./lib/use-character-tab";
import { useQueryClient } from "@tanstack/react-query";
import { ActivityStatus, useActivity, type AutoMastery } from "./character-activity";
import { Button } from "./components/ui/button";
import { readableQueryData, type Character } from "./lib/api";
import { equipmentHandValue } from "./lib/equipment-slot-copy";
import { useCopy, useLocale } from "./lib/locale";
import { masteryCopy } from "./lib/mastery-copy";
import { autoMasteryChanges, missingAutoNames } from "./lib/mastery-tree";
import { nativeNameMatcher } from "./lib/native-labels";
import { MasteryTree } from "./mastery-tree";
import { display, ReportedBuffs } from "./measurements";
import { profileLabel } from "./native-selection";
import { ProfileSaveFeedback, useProfileSave } from "./profile-settings";

type Update = {
  action: "set_auto_mastery";
  request_id: string;
  parameters: { profile: string; expected_revision: string; settings: AutoMastery };
};
type MasteryDraft = { scope: string; changes: Partial<AutoMastery>; reviewRevision: string | null };

function OrderedSettings({ field, rows, options, disabled, save }: {
  field: "masteries" | "skills"; rows: string[]; options: string[]; disabled: boolean; save: (values: string[]) => void;
}) {
  const t = useCopy(masteryCopy);
  const locale = useLocale();
  const title = t(field === "masteries" ? "autoMasteries" : "autoSkills");
  const [selected, setSelected] = useState("");
  const choices = options.filter((name) => !rows.includes(name));
  function move(index: number, delta: number) {
    const other = index + delta;
    if (other < 0 || other >= rows.length) return;
    const ordered = [...rows];
    [ordered[index], ordered[other]] = [ordered[other], ordered[index]];
    save(ordered);
  }
  return <section className="stack">
    <h3>{title}</h3>
    {rows.length ? <ol className="mastery-auto-list">{rows.map((name, index) => <li className="list-row list-row-center" key={`${name}:${index}`}>
      <span>{name}</span>
      <div className="actions">
        <Button type="button" size="xs" variant="outline" aria-label={t("moveUp", { name, position: (index + 1).toLocaleString(locale), field: title })} disabled={disabled || index === 0} onClick={() => move(index, -1)}>{t("up")}</Button>
        <Button type="button" size="xs" variant="outline" aria-label={t("moveDown", { name, position: (index + 1).toLocaleString(locale), field: title })} disabled={disabled || index === rows.length - 1} onClick={() => move(index, 1)}>{t("down")}</Button>
        <Button type="button" size="xs" variant="outline" aria-label={t("removeEntry", { name, position: (index + 1).toLocaleString(locale), field: title })} disabled={disabled} onClick={() => save(rows.filter((_, i) => i !== index))}>{t("remove")}</Button>
      </div>
    </li>)}</ol> : <p>{t("noEntries")}</p>}
    <div className="mastery-auto-add">
      <label>{t(field === "masteries" ? "addMastery" : "addSkill")}
        <select value={choices.includes(selected) ? selected : ""}
          disabled={disabled || !choices.length} onChange={(event) => setSelected(event.target.value)}>
          <option value="">{t("chooseEntry")}</option>
          {choices.map((name) => <option key={name} value={name}>{name}</option>)}
        </select>
      </label>
      <div className="actions">
        <Button type="button" size="sm" variant="outline" disabled={disabled || !choices.includes(selected)} onClick={() => {
          save([...rows, selected]);
          setSelected("");
        }}>{t("add")}</Button>
        <Button type="button" size="sm" variant="outline" disabled={disabled || !rows.length} onClick={() => save([])}>{t("clearList")}</Button>
      </div>
    </div>
  </section>;
}

function MasteryEditor({ settings, draft, confirming, reviewChanged, masteries, skills, disabled, profile, update, discard, save }: {
  settings: AutoMastery; draft: AutoMastery; confirming: boolean; reviewChanged: boolean;
  masteries: string[]; skills: string[]; disabled: boolean; profile: string;
  update: (next: AutoMastery, review?: boolean) => void; discard?: () => void; save: (values: AutoMastery) => void;
}) {
  const t = useCopy(masteryCopy);
  const locale = useLocale();
  const changes = autoMasteryChanges(settings, draft);
  const equal = Object.keys(changes).length === 0;
  const duplicate = new Set(draft.masteries).size !== draft.masteries.length || new Set(draft.skills).size !== draft.skills.length;
  const tooMany = draft.masteries.length > 32 || draft.skills.length > 256;
  const unavailable = [...new Set([
    ...missingAutoNames(settings.masteries, draft.masteries, masteries),
    ...missingAutoNames(settings.skills, draft.skills, skills),
  ])];
  const allowed = !disabled && !equal && !duplicate && !tooMany && unavailable.length === 0;
  const reviewTitle = useRef<HTMLHeadingElement>(null);
  useEffect(() => { if (confirming) reviewTitle.current?.focus(); }, [confirming]);
  return <>
    <label>{t("gap")} <select value={draft.gap} disabled={disabled} onChange={(e) => update({ ...draft, gap: Number(e.target.value) })}>
      {Array.from({ length: 10 }, (_, n) => <option key={n} value={n}>{n.toLocaleString(locale)}</option>)}
    </select></label>
    <OrderedSettings field="masteries" rows={draft.masteries} options={masteries} disabled={disabled}
      save={(rows) => update({ ...draft, masteries: rows })} />
    <OrderedSettings field="skills" rows={draft.skills} options={skills} disabled={disabled}
      save={(rows) => update({ ...draft, skills: rows })} />
    {reviewChanged && !equal && <p role="status">{t("savedSettingsChanged")}</p>}
    {duplicate && <p role="status">{t("duplicates")}</p>}
    {tooMany && <p role="status">{t("limits", { masteries: (32).toLocaleString(locale), skills: (256).toLocaleString(locale) })}</p>}
    {unavailable.length > 0 && <p role="status">{t("choicesChanged", {
      names: new Intl.ListFormat(locale).format(unavailable),
    })}</p>}
    {confirming && <section aria-label={t("review")}>
      <h3 ref={reviewTitle} tabIndex={-1}>{t("review")}</h3>
      <p>{t("reload", { profile: profileLabel(profile, locale) })}</p>
      {changes.gap !== undefined && <p>{t("gapChange", { before: settings.gap.toLocaleString(locale), after: draft.gap.toLocaleString(locale) })}</p>}
      {(["masteries", "skills"] as const).map((field) => changes[field] === undefined ? null
        : <dl key={field}>
          <dt>{t("before", { field: t(field === "masteries" ? "autoMasteries" : "autoSkills") })}</dt><dd>{settings[field].join(", ") || t("none")}</dd>
          <dt>{t("after", { field: t(field === "masteries" ? "autoMasteries" : "autoSkills") })}</dt><dd>{draft[field].join(", ") || t("none")}</dd>
        </dl>)}
    </section>}
    <div className="actions">
      {confirming ? <>
        <Button disabled={!allowed} onClick={() => { if (allowed) save(draft); }}>{t("confirm")}</Button>
        <Button variant="outline" onClick={() => update(draft)}>{t("cancelReview")}</Button>
      </> : <Button disabled={!allowed} onClick={() => update(draft, true)}>{t("reviewChanges")}</Button>}
      <Button variant="outline" disabled={!discard || disabled} onClick={discard}>{t("discard")}</Button>
    </div>
  </>;
}

export default function CharacterMasteries({ id, character, csrf, canWrite }: {
  id: string; character: Character; csrf: string; canWrite: boolean;
}) {
  const t = useCopy(masteryCopy);
  const locale = useLocale();
  const result = useActivity(id, "mastery");
  const activity = readableQueryData(result);
  const snapshot = activity?.observations?.mastery;
  const [school, setSchool] = useState("");
  const [tab, setTab] = useCharacterTab(id, "masteries");
  const [search, setSearch] = useState("");
  const [edit, setEdit] = useState<MasteryDraft | null>(null);
  const [submitted, setSubmitted] = useState<{ scope: string; revision: string; previousReceipt: string | null }>();
  const client = useQueryClient();
  const save = useProfileSave<Update>(id, csrf, canWrite);
  const scope = typeof character.profile === "string" ? JSON.stringify([id, character.profile]) : null;
  const appliedReceipt = submitted && save.status === "done" && submitted.previousReceipt !== save.receipt ? save.receipt : null;
  const submittedScope = submitted?.scope;
  useEffect(() => {
    setEdit((current) => current?.scope === scope ? current : null);
  }, [scope]);
  useEffect(() => {
    if (appliedReceipt) {
      setEdit((current) => current?.scope === submittedScope ? null : current);
      void client.invalidateQueries({ queryKey: ["character-activity", id] });
    }
  }, [appliedReceipt, client, id, submittedScope]);
  const disciplines = snapshot?.disciplines ?? [];
  const disciplineNames = new Map(disciplines.map(({ id, name }) => [id, name]));
  const disciplineName = (value: number | null) => value === null ? undefined : disciplineNames.get(value);
  const matchesLabel = nativeNameMatcher(search, activity?.search_locale);
  const matches = (name: string, mastery: number | null) => {
    if (school && String(mastery) !== school) return false;
    const discipline = disciplineName(mastery);
    return matchesLabel(name) || (discipline !== undefined && matchesLabel(discipline));
  };
  const learned = snapshot?.skills?.filter((row) => matches(row.name, row.mastery));
  const books = snapshot?.catalog?.filter((row) => matches(row.name, row.mastery));
  const revision = snapshot?.edit_revision;
  const profile = snapshot?.profile;
  const awaitingReadback = !!appliedReceipt && submittedScope === scope && submitted?.revision === revision;
  const writable = scope !== null && canWrite && Boolean(csrf) && character.online && !result.error && activity?.fresh === true && profile != null && profile === character.profile
    && revision != null && revision === character.mastery_edit_revision;
  const activeEdit = edit?.scope === scope ? edit : null;
  const saved = snapshot?.auto;
  const draft = saved ? { ...saved, ...activeEdit?.changes } : null;
  const reviewRevision = activeEdit?.reviewRevision;
  const confirming = reviewRevision != null && reviewRevision === revision;
  const reviewChanged = reviewRevision != null && !confirming;
  const disabled = save.blocked || awaitingReadback;

  function update(settings: AutoMastery, review = false) {
    if (!writable || scope === null || revision == null || !saved || disabled) return;
    const changes = autoMasteryChanges(saved, settings);
    setEdit(Object.keys(changes).length ? { scope, changes, reviewRevision: review ? revision : null } : null);
  }

  const maxMastery = Math.max(character.level || 1, ...disciplines.map((d) => d.level ?? 0));
  return <div className="stack">
    <ActivityStatus result={result} />
    {disciplines.length > 0 ? (
      <div className="card-grid" aria-label={t("masteries")}>
        {disciplines.map((row) => {
          const autoOn = saved?.masteries.includes(row.name);
          const pct = row.level != null ? Math.max(0, Math.min(100, (row.level / maxMastery) * 100)) : 0;
          return (
            <section className="panel mastery-card" key={row.id}>
              <div className="row">
                <strong>{row.name}</strong>
                <span className="badge" data-tone={row.level && row.level >= character.level ? "ok" : undefined}>
                  {row.level == null ? "—" : t("levelBadge", { level: row.level.toLocaleString(locale) })}
                </span>
              </div>
              <div className="vital-bar" data-vital="xp" aria-hidden="true">
                <span style={{ width: `${pct}%` }} />
              </div>
              <small className="muted">
                {row.category ? `${row.category} · ` : ""}{t(autoOn == null ? "unavailable" : autoOn ? "autoOn" : "autoOff")}
              </small>
            </section>
          );
        })}
      </div>
    ) : snapshot?.disciplines == null && character.masteries != null && (
      <section className="panel">
        <h2 className="card-label">{t("masteries")}</h2>
        <p>{display(character.masteries, locale)}</p>
      </section>
    )}
    <div className="workspace-main-side">
      <section className="panel stack">
        <div className="row">
          <h2>{t("skills")}</h2>
          <div className="segmented" role="group" aria-label={t("views")}>
            <Button type="button" size="sm" aria-pressed={tab === "tree"} variant="ghost" onClick={() => setTab("tree")}>{t("tree")}</Button>
            <Button type="button" size="sm" aria-pressed={tab === "learned"} variant="ghost" onClick={() => setTab("learned")}>{t("learned")}</Button>
            <Button type="button" size="sm" aria-pressed={tab === "catalog"} variant="ghost" onClick={() => setTab("catalog")}>{t("catalog")}</Button>
          </div>
        </div>
        <div className="filter-bar">
          <div className="filter-search">
            <input type="search" aria-label={t("search")} placeholder={t("search")} value={search} onChange={(e) => setSearch(e.target.value)} />
          </div>
          <label>{t("mastery")} <select value={school} onChange={(e) => setSchool(e.target.value)}>
            <option value="">{t("allMasteries")}</option>{disciplines.map((row) => <option key={row.id} value={row.id}>{row.name}</option>)}
          </select></label>
        </div>
        {tab === "tree" ? snapshot ? <MasteryTree snapshot={snapshot} listed={writable ? draft : saved ?? null} blocked={disabled}
          school={school} matchesLabel={matchesLabel} change={writable && saved ? (next) => update(next, true) : undefined} />
          : <p>{t("missingMasteries")}</p>
          : tab === "learned" ? learned == null ? <p>{t("missingLearned")}</p>
          : learned.length ? <div className="table-scroll" role="region" tabIndex={0} aria-label={t("learned")}><table>
            <thead><tr><th>{t("skill")}</th><th>{t("mastery")}</th><th>{t("level")}</th><th>{t("state")}</th></tr></thead>
            <tbody>{learned.map((row) => <tr key={row.id}>
              <th scope="row">{row.name}{snapshot?.auto?.skills.includes(row.name) && ` · ${t("auto")}`}</th><td>{disciplineName(row.mastery) ?? "—"}</td>
              <td>{row.level?.toLocaleString(locale) ?? "—"}</td><td>{row.active ? t("active") : row.can_cast === true ? t("canCast") : row.can_cast === false ? t("unavailable") : "—"}</td>
            </tr>)}</tbody>
          </table></div> : <p>{t("noMatchingLearned")}</p>
          : books == null ? <p>{t("missingCatalog")}</p>
          : books.length ? <div className="table-scroll" role="region" tabIndex={0} aria-label={t("catalog")}><table>
            <thead><tr><th>{t("skillBook")}</th><th>{t("mastery")}</th><th>{t("series")}</th><th>{t("requiredLevel")}</th></tr></thead>
            <tbody>{books.map((row) => <tr key={`${row.mastery}:${row.id}`}>
              <th scope="row">{row.name}{snapshot?.auto?.skills.includes(row.name) && ` · ${t("auto")}`}</th><td>{disciplineName(row.mastery) ?? "—"}</td>
              <td>{row.series?.toLocaleString(locale) ?? "—"}</td><td>{row.required_level.toLocaleString(locale)}</td>
            </tr>)}</tbody>
          </table></div> : <p>{t("noBooks")}</p>}
      </section>
      <div className="stack">
        <section className="panel stack">
          <h2 className="card-label">{t("autoLeveling")}</h2>
          {profile != null && <small className="muted">{t("currentProfile", { profile: profileLabel(profile, locale) })}</small>}
          {saved == null ? <p>{t("missingAuto")}</p>
            : writable && scope !== null && profile != null && revision != null && draft ? <MasteryEditor key={scope}
              settings={saved} draft={draft} confirming={confirming} reviewChanged={reviewChanged} profile={profile}
              masteries={[...new Set(disciplines.map((row) => row.name))].sort()}
              skills={[...new Set([...(snapshot?.skills ?? []), ...(snapshot?.catalog ?? [])].map((row) => row.name))].sort()}
              disabled={disabled} update={update} discard={activeEdit ? () => setEdit(null) : undefined} save={(settings) => {
                if (!confirming || disabled) return;
                setSubmitted({ scope, revision, previousReceipt: save.receipt });
                save.submit({ action: "set_auto_mastery", request_id: crypto.randomUUID(),
                  parameters: { profile, expected_revision: revision, settings } });
                setEdit((current) => current && { ...current, reviewRevision: null });
              }} />
            : <dl><div><dt>{t("gap")}</dt><dd>{saved.gap.toLocaleString(locale)}</dd></div>
              <div><dt>{t("autoMasteries")}</dt><dd>{saved.masteries.join(", ") || t("none")}</dd></div>
              <div><dt>{t("autoSkills")}</dt><dd>{saved.skills.join(", ") || t("none")}</dd></div></dl>}
          {awaitingReadback && <p role="status">{t("waitingForSavedSettings")}</p>}
          {canWrite && <ProfileSaveFeedback save={save} label={t("save")} />}
        </section>
        <section className="panel">
          <h2 className="card-label">{t("gearAndBuffs")}</h2>
          <dl>
            <div><dt>{t("weapon")}</dt><dd>{equipmentHandValue(character.weapon, locale)}</dd></div>
            <div><dt>{t("shield")}</dt><dd>{equipmentHandValue(character.shield, locale)}</dd></div>
            <div><dt>{t("lowestDurability")}</dt><dd>{display(character.durability, locale)}</dd></div>
            <div><dt>{t("sp")}</dt><dd>{display(character.sp, locale)}</dd></div>
            <ReportedBuffs character={character} />
          </dl>
        </section>
      </div>
    </div>
  </div>;
}
