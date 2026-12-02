import { useState } from "react";
import { Button } from "./components/ui/button";
import type { Character } from "./lib/api";
import { useCopy, useLocale } from "./lib/locale";
import { trainingAreaCopy } from "./lib/training-area-copy";
import { profileLabel } from "./native-selection";
import type { SavedTrainingArea } from "./profile-settings";
import type { AreaManagementChanges, TrainingAreaTarget } from "./training-area-edit";

export type AreaManagementTarget = TrainingAreaTarget & {
  area: SavedTrainingArea;
  operation: AreaManagementChanges["operation"];
};

export function TrainingAreaActions({ area, editable, canDelete, busy, onEdit, onManage, onScript, onCurrent, onChooseMonster, enable }: {
  area: SavedTrainingArea; editable: boolean; canDelete: boolean; busy: boolean;
  onEdit: () => void; onManage: (operation: AreaManagementTarget["operation"]) => void;
  onScript?: (origin: HTMLButtonElement) => void;
  onCurrent?: () => void;
  onChooseMonster?: () => void;
  enable?: (() => void) | null;
}) {
  const t = useCopy(trainingAreaCopy);
  const [copy, setCopy] = useState<"copied" | "manual">();
  const coordinates = [area.region, area.x, area.y, area.z];
  const position = area.region && coordinates.every((part) => part != null) ? coordinates.join(",") : null;
  const management = editable ? area.management : undefined;
  if (!position && !(editable && area.radius_based) && !management && !onScript && enable === undefined) return null;
  return <details className="training-area-actions-details">
    <summary aria-label={t("actionsFor", { name: area.name })}>{t("actions")}</summary>
    <div className="actions">
      {enable !== undefined && <Button type="button" size="sm" variant="outline" disabled={busy || !enable}
        onClick={enable ?? undefined}>{t("enable")}</Button>}
      {position && <Button type="button" size="sm" variant="outline" onClick={async () => {
        try {
          await navigator.clipboard.writeText(position);
          setCopy("copied");
        } catch {
          setCopy("manual");
        }
      }}>{t("copy")}</Button>}
      {copy === "copied" && position && <span role="status">{t("copied")}</span>}
      {copy === "manual" && position && <label>{t("coordinates")}{" "}<input value={position} readOnly
        onFocus={(event) => event.currentTarget.select()} /></label>}
      {editable && area.radius_based && <Button type="button" size="sm" variant="outline" disabled={busy}
        onClick={onEdit}>{t("setCoordinates")}</Button>}
      {onCurrent && <Button type="button" size="sm" variant="outline" disabled={busy} onClick={onCurrent}>{t("useCurrent")}</Button>}
      {onChooseMonster && <Button type="button" size="sm" variant="outline" disabled={busy} onClick={onChooseMonster}>{t("chooseMonster")}</Button>}
      {onScript && <Button type="button" size="sm" variant="outline" aria-haspopup="dialog" disabled={busy}
        onClick={(event) => onScript(event.currentTarget)}>{t("changeScript")}</Button>}
      {management && <>
        <Button type="button" size="sm" variant="outline" disabled={busy || management.unresolved_reference}
          onClick={() => onManage("rename")}>{t("rename")}</Button>
        <Button type="button" size="sm" variant="outline" disabled={busy || !canDelete}
          onClick={() => onManage("delete")}>{t("delete")}</Button>
        {management.unresolved_reference && <small>{t("referenced")}</small>}
      </>}
    </div>
  </details>;
}

export function ReviewAreaManagement({ target, areas, character, current, submit, cancel }: {
  target: AreaManagementTarget; areas: SavedTrainingArea[]; character: Character; current: boolean;
  submit: (changes: AreaManagementChanges) => void; cancel: () => void;
}) {
  const t = useCopy(trainingAreaCopy);
  const locale = useLocale();
  const { area, operation, profile } = target;
  const renaming = operation === "rename";
  const [name, setName] = useState(area.name);
  const proposed = name.trim();
  const collision = areas.some((other) => other.name !== area.name && other.name.toLowerCase() === proposed.toLowerCase());
  const valid = proposed !== area.name && proposed.length > 0 && Array.from(proposed).length <= 120
    && !/[\u0000-\u001f\u007f-\u009f]/.test(proposed) && !collision;
  const links = area.management?.linked_conditions ?? 0;
  return <form className="stack" aria-label={t(renaming ? "renameArea" : "deleteArea")}
    onSubmit={(event) => {
      event.preventDefault();
      if (!current || (renaming && !valid)) return;
      if (renaming) submit({ operation: "rename", name: area.name, new_name: proposed });
      else submit({ operation: "delete", name: area.name, remove_linked_conditions: links > 0 ? true : undefined });
    }}>
    <h3>{t(renaming ? "renameNamed" : "deleteNamed", { name: area.name })}</h3>
    <p>{t("target", { name: character.name, server: character.server, profile: profileLabel(profile, locale) })}</p>
    {renaming && <label>{t("newName")}{" "}<input autoFocus value={name} required aria-invalid={collision}
      onChange={(event) => setName(event.target.value)} /></label>}
    {renaming && collision && <p role="alert">{t("duplicate")}</p>}
    {links > 0 && <p>{t(renaming ? (links === 1 ? "retargetOne" : "retargetMany") : (links === 1 ? "removeOne" : "removeMany"),
      { count: links.toLocaleString(locale) })}</p>}
    {!current && <p role="status">{t("fresh")}</p>}
    <div className="actions">
      <Button type="submit" disabled={!current || (renaming && !valid)}>
        {t(renaming ? "confirmRename" : "confirmDelete")}
      </Button>
      <Button type="button" variant="outline" autoFocus={!renaming} onClick={cancel}>{t("cancel")}</Button>
    </div>
  </form>;
}
