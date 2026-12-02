import { Fragment, type ComponentProps, type ReactNode } from "react";
import type { CharacterChoice } from "./lib/character-choices";
import { useCopy } from "./lib/locale";
import { useCharacterSections } from "./lib/roster-organization";
import { rosterTableCopy } from "./lib/roster-table-copy";

export function GroupedCharacterSelect({ characters = [], children, ...props }: ComponentProps<"select"> & {
  characters?: readonly CharacterChoice[];
}) {
  const sections = useCharacterSections(characters);
  const t = useCopy(rosterTableCopy);
  return <select {...props}>{children}{sections.map(({ group, members }) => {
    const options = members.map(({ id, server, name }) => <option key={id} value={id}>{server} · {name}</option>);
    return group || sections.length > 1
      ? <optgroup key={group?.id ?? "ungrouped"} label={group?.name ?? t("ungrouped")}>{options}</optgroup>
      : <Fragment key="ungrouped">{options}</Fragment>;
  })}</select>;
}

export function GroupedCharacterChoices<T extends { id: number }>({ characters, render }: {
  characters: readonly T[];
  render: (character: T) => ReactNode;
}) {
  const sections = useCharacterSections(characters);
  const t = useCopy(rosterTableCopy);
  return sections.map(({ group, members }) => {
    const choices = members.map((character) => <Fragment key={character.id}>{render(character)}</Fragment>);
    return group || sections.length > 1
      ? <fieldset className="character-choice-group" key={group?.id ?? "ungrouped"}>
        <legend className="character-group-label">{group?.name ?? t("ungrouped")}</legend>
        {choices}
      </fieldset>
      : <Fragment key="ungrouped">{choices}</Fragment>;
  });
}

export function CharacterRowGroups<T extends { id: number }>({ characters, columns, render }: {
  characters: readonly T[];
  columns: number;
  render: (character: T) => ReactNode;
}) {
  const sections = useCharacterSections(characters);
  const t = useCopy(rosterTableCopy);
  return sections.map(({ group, members }) => <tbody key={group?.id ?? "ungrouped"}>
    {(group || sections.length > 1) && <tr className="character-table-group">
      <th scope="rowgroup" colSpan={columns} className="character-group-label">{group?.name ?? t("ungrouped")}</th>
    </tr>}
    {members.map((character) => <Fragment key={character.id}>{render(character)}</Fragment>)}
  </tbody>);
}

export function CharacterListGroups<T extends { id: number }>({ characters, className, render }: {
  characters: readonly T[];
  className?: string;
  render: (character: T) => ReactNode;
}) {
  const sections = useCharacterSections(characters);
  const t = useCopy(rosterTableCopy);
  return sections.map(({ group, members }) => {
    const label = group?.name ?? (sections.length > 1 ? t("ungrouped") : undefined);
    return <div className="character-list-group" key={group?.id ?? "ungrouped"}>
      {label && <div className="character-group-label">{label}</div>}
      <ul className={className} aria-label={label}>
        {members.map((character) => <Fragment key={character.id}>{render(character)}</Fragment>)}
      </ul>
    </div>;
  });
}
