import { useId, useState, type ReactNode } from "react";
import { Menu } from "@base-ui/react/menu";
import { ChevronDown, ChevronRight } from "lucide-react";
import type { AutoMastery, Mastery } from "./character-activity";
import { Button } from "./components/ui/button";
import { applyAutoNames, learnedBookLevels, masteryBooks } from "./lib/mastery-tree";

type AutoField = "masteries" | "skills";
type Action = { label: string; disabled?: boolean; apply?: () => void };

function TreeRow({ name, detail, context, auto, actions, children }: {
  name: string; detail?: string; context?: string; auto?: boolean; actions?: Action[]; children?: ReactNode;
}) {
  const [expanded, setExpanded] = useState(false);
  const [menu, setMenu] = useState<{ anchor?: Element } | null>(null);
  const trigger = useId();
  const scopedName = context ? `${name} in ${context}` : name;
  const title = <><span>{name}</span>{detail && <small className="muted">{detail}</small>}{auto && <span className="muted">Auto</span>}</>;
  return <li>
    <div className="mastery-tree-row" onContextMenu={actions ? (event) => {
      event.preventDefault();
      setMenu({ anchor: event.target instanceof Element ? event.target : event.currentTarget });
    } : undefined}>
      {children ? <Button type="button" variant="ghost" className="mastery-tree-name" aria-expanded={expanded}
        onClick={() => setExpanded(!expanded)}>
        {expanded ? <ChevronDown aria-hidden="true" /> : <ChevronRight aria-hidden="true" />}{title}
      </Button> : <div className="mastery-tree-name">{title}</div>}
      {actions && <Menu.Root open={menu !== null} triggerId={trigger}
        onOpenChange={(open) => setMenu(open ? {} : null)} modal={false}>
        <Menu.Trigger id={trigger} render={<Button type="button" variant="outline" size="sm"
          aria-label={`Actions for ${scopedName}`} />}>Actions</Menu.Trigger>
        <Menu.Portal>
          <Menu.Positioner className="theme-positioner" anchor={menu?.anchor} align="end" sideOffset={8}>
            <Menu.Popup className="theme-menu" aria-label={`Automation for ${scopedName}`}>
              {actions.map((action) => <Menu.Item className="theme-menu-item" key={action.label}
                disabled={action.disabled} onClick={action.apply}>{action.label}</Menu.Item>)}
            </Menu.Popup>
          </Menu.Positioner>
        </Menu.Portal>
      </Menu.Root>}
    </div>
    {expanded && <ul className="mastery-tree-children">{children}</ul>}
  </li>;
}

export function MasteryTree({ snapshot, listed, change, blocked, school, search }: {
  snapshot: Mastery; listed: AutoMastery | null; change?: (next: AutoMastery) => void;
  blocked: boolean; school: string; search: string;
}) {
  const branches = masteryBooks(snapshot.catalog);
  const levels = learnedBookLevels(snapshot.skills);
  const disciplines = snapshot.disciplines ?? [];
  const term = search.trim().toLocaleLowerCase();
  function action(label: string, field: AutoField, names: string[], enable: boolean): Action {
    if (!listed || !change) return { label, disabled: true };
    const next = applyAutoNames(listed[field], names, enable);
    return { label, disabled: blocked || next === listed[field] || next.length > (field === "skills" ? 256 : 32),
      apply: () => change({ ...listed, [field]: next }) };
  }
  function single(name: string, field: AutoField) {
    const enabled = listed?.[field].includes(name) === true;
    return action(enabled ? "Turn off automatic leveling" : "Turn on automatic leveling", field, [name], !enabled);
  }
  function bulk(names: string[], mastery = false) {
    return [action(mastery ? "Auto-level all skills" : "Auto-level this series", "skills", names, true),
      action(mastery ? "Remove skill automation" : "Remove series automation", "skills", names, false)];
  }
  const visible = disciplines.filter((discipline) => {
    if (school && school !== String(discipline.id)) return false;
    if (discipline.name.toLocaleLowerCase().includes(term)) return true;
    return [...(branches.get(discipline.id)?.values() ?? [])].some((books) =>
      books.some(({ name }) => name.toLocaleLowerCase().includes(term)))
      || (snapshot.skills ?? []).some((skill) => skill.mastery === discipline.id && skill.name.toLocaleLowerCase().includes(term));
  });
  if (!visible.length) return <p>{snapshot.disciplines == null ? "Mastery observations are unavailable." : "No matching masteries."}</p>;

  return <ul className="mastery-tree">
    {visible.map((discipline) => {
      const series = [...(branches.get(discipline.id)?.entries() ?? [])];
      const allNames = series.flatMap(([, books]) => books.map((book) => book.name));
      const learned = (snapshot.skills ?? []).filter((skill) => skill.mastery === discipline.id);
      const matches = (name: string) => discipline.name.toLocaleLowerCase().includes(term) || name.toLocaleLowerCase().includes(term);
      const detail = [discipline.category, discipline.level == null ? "Level unavailable" : `Level ${discipline.level}`]
        .filter(Boolean).join(" · ");
      return <TreeRow key={discipline.id} name={discipline.name} detail={detail} auto={listed?.masteries.includes(discipline.name)}
        actions={change && [single(discipline.name, "masteries"), { label: "Level up now", disabled: true }, ...bulk(allNames, true)]}>
        {series.length ? series.map(([number, books]) => {
          const filtered = books.filter(({ name }) => matches(name));
          if (!filtered.length) return null;
          const name = number == null ? "Unassigned books" : `Series ${number}`;
          return <TreeRow key={number ?? "unassigned"} name={name} detail={books[0]?.name} context={discipline.name}
            actions={change && number != null ? bulk(books.map((book) => book.name)) : undefined}>
            {filtered.map((book) => {
              const level = levels.get(`${book.mastery}:${book.id}`);
              return <TreeRow key={book.id} name={book.name} context={discipline.name}
                detail={level == null ? `Requires level ${book.required_level}` : `Level ${level}`}
                auto={listed?.skills.includes(book.name)} actions={change && [single(book.name, "skills"), { label: "Learn now", disabled: true }]} />;
            })}
          </TreeRow>;
        }) : learned.filter(({ name }) => matches(name)).map((skill) => <TreeRow key={skill.id} name={skill.name} context={discipline.name}
          detail={skill.level == null ? undefined : `Level ${skill.level}`} auto={listed?.skills.includes(skill.name)}
          actions={change && [single(skill.name, "skills"), { label: "Learn now", disabled: true }]} />)}
        {!series.length && !learned.length && <li className="muted">Skill books are unavailable for this mastery.</li>}
      </TreeRow>;
    })}
  </ul>;
}
