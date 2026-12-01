import { useState } from "react";
import { Button } from "./components/ui/button";
import type { Character } from "./lib/api";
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
  onScript?: () => void;
  onCurrent?: () => void;
  onChooseMonster?: () => void;
  enable?: (() => void) | null;
}) {
  const [copy, setCopy] = useState<"copied" | "manual">();
  const coordinates = [area.region, area.x, area.y, area.z];
  const position = area.region && coordinates.every((part) => part != null) ? coordinates.join(",") : null;
  const management = editable ? area.management : undefined;
  if (!position && !(editable && area.radius_based) && !management && !onScript && enable === undefined) return null;
  return <details>
    <summary aria-label={`Actions for ${area.name}`}>Actions</summary>
    <div className="stack">
      {enable !== undefined && <Button type="button" size="sm" variant="outline" disabled={busy || !enable}
        onClick={enable ?? undefined}>Enable</Button>}
      {position && <Button type="button" size="sm" variant="outline" onClick={async () => {
        try {
          await navigator.clipboard.writeText(position);
          setCopy("copied");
        } catch {
          setCopy("manual");
        }
      }}>Copy coordinates</Button>}
      {copy === "copied" && position && <span role="status">Coordinates copied</span>}
      {copy === "manual" && position && <label>Coordinates{" "}<input value={position} readOnly
        onFocus={(event) => event.currentTarget.select()} /></label>}
      {editable && area.radius_based && <Button type="button" size="sm" variant="outline" disabled={busy}
        onClick={onEdit}>Set coordinates and radii</Button>}
      {onCurrent && <Button type="button" size="sm" variant="outline" disabled={busy} onClick={onCurrent}>Use my position</Button>}
      {onChooseMonster && <Button type="button" size="sm" variant="outline" disabled={busy} onClick={onChooseMonster}>Choose monster</Button>}
      {onScript && <Button type="button" size="sm" variant="outline" disabled={busy} onClick={onScript}>Change script</Button>}
      {management && <>
        <Button type="button" size="sm" variant="outline" disabled={busy || management.unresolved_reference}
          onClick={() => onManage("rename")}>Rename</Button>
        <Button type="button" size="sm" variant="outline" disabled={busy || !canDelete}
          onClick={() => onManage("delete")}>Delete</Button>
        {management.unresolved_reference && <small>This area may be used by another native setting.</small>}
      </>}
    </div>
  </details>;
}

export function ReviewAreaManagement({ target, areas, character, current, submit, cancel }: {
  target: AreaManagementTarget; areas: SavedTrainingArea[]; character: Character; current: boolean;
  submit: (changes: AreaManagementChanges) => void; cancel: () => void;
}) {
  const { area, operation, profile } = target;
  const renaming = operation === "rename";
  const [name, setName] = useState(area.name);
  const proposed = name.trim();
  const collision = areas.some((other) => other.name !== area.name && other.name.toLowerCase() === proposed.toLowerCase());
  const valid = proposed !== area.name && proposed.length > 0 && Array.from(proposed).length <= 120
    && !/[\u0000-\u001f\u007f-\u009f]/.test(proposed) && !collision;
  const links = area.management?.linked_conditions ?? 0;
  return <form className="stack" aria-label={renaming ? "Rename training area" : "Delete training area"}
    onSubmit={(event) => {
      event.preventDefault();
      if (!current || (renaming && !valid)) return;
      if (renaming) submit({ operation: "rename", name: area.name, new_name: proposed });
      else submit({ operation: "delete", name: area.name, remove_linked_conditions: links > 0 ? true : undefined });
    }}>
    <h3>{renaming ? "Rename" : "Delete"} {area.name}</h3>
    <p>{character.name} on {character.server} · {profileLabel(profile)}</p>
    {renaming && <label>New area name{" "}<input autoFocus value={name} required aria-invalid={collision}
      onChange={(event) => setName(event.target.value)} /></label>}
    {renaming && collision && <p role="alert">An area with that name already exists.</p>}
    {links > 0 && <p>{renaming ? "Retarget" : "Remove"} {links} linked level {links === 1 ? "condition" : "conditions"}.</p>}
    {!current && <p role="status">A fresh matching profile and area are required.</p>}
    <div className="actions">
      <Button type="submit" disabled={!current || (renaming && !valid)}>
        {renaming ? "Confirm rename" : "Confirm delete"}
      </Button>
      <Button type="button" variant="outline" autoFocus={!renaming} onClick={cancel}>Cancel</Button>
    </div>
  </form>;
}
