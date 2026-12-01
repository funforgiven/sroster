import { useId, useState, type ReactNode } from "react";
import { Menu } from "@base-ui/react/menu";
import { ChevronDown, ChevronRight } from "lucide-react";
import type { AutoMastery, Mastery } from "./character-activity";
import { Button } from "./components/ui/button";
import { useCopy, useLocale } from "./lib/locale";
import { masteryCopy } from "./lib/mastery-copy";
import { applyAutoNames, learnedBookLevels, masteryBooks } from "./lib/mastery-tree";

type AutoField = "masteries" | "skills";
type Action = { label: keyof typeof masteryCopy; disabled?: boolean; apply?: () => void };

function TreeRow({ name, detail, context, auto, actions, children }: {
  name: string; detail?: string; context?: string; auto?: boolean; actions?: Action[]; children?: ReactNode;
}) {
  const t = useCopy(masteryCopy);
  const [expanded, setExpanded] = useState(false);
  const [menu, setMenu] = useState<{ anchor?: Element } | null>(null);
  const trigger = useId();
  const scopedName = context ? t("inContext", { name, context }) : name;
  const title = <><span>{name}</span>{detail && <small className="muted">{detail}</small>}{auto && <span className="muted">{t("auto")}</span>}</>;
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
          aria-label={t("actionsFor", { name: scopedName })} />}>{t("actions")}</Menu.Trigger>
        <Menu.Portal>
          <Menu.Positioner className="theme-positioner" anchor={menu?.anchor} align="end" sideOffset={8}>
            <Menu.Popup className="theme-menu" aria-label={t("automationFor", { name: scopedName })}>
              {actions.map((action) => <Menu.Item className="theme-menu-item" key={action.label}
                disabled={action.disabled} onClick={action.apply}>{t(action.label)}</Menu.Item>)}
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
  const t = useCopy(masteryCopy);
  const locale = useLocale();
  const branches = masteryBooks(snapshot.catalog);
  const levels = learnedBookLevels(snapshot.skills);
  const disciplines = snapshot.disciplines ?? [];
  const term = search.trim().toLocaleLowerCase();
  function action(label: Action["label"], field: AutoField, names: string[], enable: boolean): Action {
    if (!listed || !change) return { label, disabled: true };
    const next = applyAutoNames(listed[field], names, enable);
    return { label, disabled: blocked || next === listed[field] || next.length > (field === "skills" ? 256 : 32),
      apply: () => change({ ...listed, [field]: next }) };
  }
  function single(name: string, field: AutoField) {
    const enabled = listed?.[field].includes(name) === true;
    return action(enabled ? "autoDisable" : "autoEnable", field, [name], !enabled);
  }
  function bulk(names: string[], mastery = false) {
    return [action(mastery ? "autoAll" : "autoSeries", "skills", names, true),
      action(mastery ? "removeAll" : "removeSeries", "skills", names, false)];
  }
  const visible = disciplines.filter((discipline) => {
    if (school && school !== String(discipline.id)) return false;
    if (discipline.name.toLocaleLowerCase().includes(term)) return true;
    return [...(branches.get(discipline.id)?.values() ?? [])].some((books) =>
      books.some(({ name }) => name.toLocaleLowerCase().includes(term)))
      || (snapshot.skills ?? []).some((skill) => skill.mastery === discipline.id && skill.name.toLocaleLowerCase().includes(term));
  });
  if (!visible.length) return <p>{t(snapshot.disciplines == null ? "missingMasteries" : "noMasteries")}</p>;

  return <ul className="mastery-tree">
    {visible.map((discipline) => {
      const series = [...(branches.get(discipline.id)?.entries() ?? [])];
      const allNames = series.flatMap(([, books]) => books.map((book) => book.name));
      const learned = (snapshot.skills ?? []).filter((skill) => skill.mastery === discipline.id);
      const matches = (name: string) => discipline.name.toLocaleLowerCase().includes(term) || name.toLocaleLowerCase().includes(term);
      const detail = [discipline.category, discipline.level == null ? t("unknownLevel") : t("levelBadge", { level: discipline.level.toLocaleString(locale) })]
        .filter(Boolean).join(" · ");
      return <TreeRow key={discipline.id} name={discipline.name} detail={detail} auto={listed?.masteries.includes(discipline.name)}
        actions={change && [single(discipline.name, "masteries"), { label: "levelNow", disabled: true }, ...bulk(allNames, true)]}>
        {series.length ? series.map(([number, books]) => {
          const filtered = books.filter(({ name }) => matches(name));
          if (!filtered.length) return null;
          const name = number == null ? t("unassigned") : t("seriesNumber", { number: number.toLocaleString(locale) });
          return <TreeRow key={number ?? "unassigned"} name={name} detail={books[0]?.name} context={discipline.name}
            actions={change && number != null ? bulk(books.map((book) => book.name)) : undefined}>
            {filtered.map((book) => {
              const level = levels.get(`${book.mastery}:${book.id}`);
              return <TreeRow key={book.id} name={book.name} context={discipline.name}
                detail={level == null ? t("requiresLevel", { level: book.required_level.toLocaleString(locale) }) : t("levelBadge", { level: level.toLocaleString(locale) })}
                auto={listed?.skills.includes(book.name)} actions={change && [single(book.name, "skills"), { label: "learnNow", disabled: true }]} />;
            })}
          </TreeRow>;
        }) : learned.filter(({ name }) => matches(name)).map((skill) => <TreeRow key={skill.id} name={skill.name} context={discipline.name}
          detail={skill.level == null ? undefined : t("levelBadge", { level: skill.level.toLocaleString(locale) })} auto={listed?.skills.includes(skill.name)}
          actions={change && [single(skill.name, "skills"), { label: "learnNow", disabled: true }]} />)}
        {!series.length && !learned.length && <li className="muted">{t("missingBooks")}</li>}
      </TreeRow>;
    })}
  </ul>;
}
