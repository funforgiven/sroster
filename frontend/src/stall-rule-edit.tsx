import { useEffect, useId, useRef } from "react";
import { Dialog } from "@base-ui/react/dialog";
import { Menu } from "@base-ui/react/menu";
import { useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import type { Character } from "./lib/api";
import { copyFor, useCopy, useLocale, type Locale } from "./lib/locale";
import { stallCopy } from "./lib/stall-copy";
import { useProfileSave } from "./profile-settings";

export type StallRule = {
  id: number; code: string | null; name: string | null;
  stall: boolean | null; stall_price: string | null;
  consignment: boolean | null; consignment_price: string | null; quantity: number | null;
};
const fields = ["stall", "stall_price", "consignment", "consignment_price", "quantity"] as const;
type Field = (typeof fields)[number];
export type StallRuleChanges = Partial<{ [Key in Field]: NonNullable<StallRule[Key]> }>;
type Command = { action: "edit_stall_rules"; request_id: string;
  parameters: { expected_revision: string; item_ids: number[]; changes: StallRuleChanges } };
export type StallRuleEdit = { scope: string; rows: StallRule[]; values: Partial<Record<Field, string>> };

export const stallRuleFlag = (value: boolean | null | undefined, locale: Locale) => value == null ? "—" : copyFor(stallCopy, locale)(value ? "yes" : "no");
export const stallRuleGold = (value: string | null | undefined, locale: Locale) => value == null ? "—" : BigInt(value).toLocaleString(locale);
export const stallRuleLabel = (row: StallRule, locale: Locale) => row.name ?? row.code ?? copyFor(stallCopy, locale)("itemFallback", { id: String(row.id) });
export const selectableStallRule = (row: StallRule) => row.code !== null && fields.some((field) => row[field] !== null);

export function useStallRuleSave(id: string, csrf: string, canWrite: boolean) {
  const client = useQueryClient();
  const save = useProfileSave<Command>(id, csrf, canWrite);
  useEffect(() => {
    if (save.status === "done") {
      void client.invalidateQueries({ queryKey: ["stall-rules", id] });
      void client.invalidateQueries({ queryKey: ["stall-inventory", id] });
    }
  }, [client, id, save.status]);
  return { ...save, submitRules(revision: string, rows: StallRule[], changes: StallRuleChanges) {
    save.submit({ action: "edit_stall_rules", request_id: crypto.randomUUID(), parameters: {
      expected_revision: revision, item_ids: rows.map((row) => row.id), changes,
    } });
  } };
}

export function StallRuleActions({ row, disabled, open, anchor, slot, onOpen, onChange, onOpenFilter }: {
  row: StallRule; disabled?: boolean; open: boolean; anchor?: Element; slot?: number;
  onOpen: (open: boolean, trigger: HTMLButtonElement | null) => void;
  onChange?: (trigger: HTMLButtonElement | null) => void; onOpenFilter?: () => void;
}) {
  const t = useCopy(stallCopy);
  const locale = useLocale();
  const trigger = useId();
  const button = useRef<HTMLButtonElement>(null);
  const name = stallRuleLabel(row, locale);
  return <Menu.Root open={open} triggerId={trigger} onOpenChange={(next) => onOpen(next, button.current)} modal={false}>
    <Menu.Trigger id={trigger} ref={button} render={<Button size="sm" variant="outline" disabled={disabled}
      aria-label={slot === undefined ? t("actionsFor", { name, id: String(row.id) })
        : t("inventoryActionsFor", { item: name, slot: slot.toLocaleString(locale) })} />}>{t("actions")}</Menu.Trigger>
    <Menu.Portal><Menu.Positioner className="theme-positioner" anchor={anchor} align="end" sideOffset={8}>
      <Menu.Popup className="theme-menu" aria-label={t("rulesFor", { item: name })}>
        {onChange && <Menu.Item className="theme-menu-item" disabled={disabled} onClick={() => onChange(button.current)}>{t("edit")}</Menu.Item>}
        {onOpenFilter && <Menu.Item className="theme-menu-item" onClick={onOpenFilter}>{t("openRule")}</Menu.Item>}
      </Menu.Popup>
    </Menu.Positioner></Menu.Portal>
  </Menu.Root>;
}

const maxQuantity = 2_147_483_647;
const maxGold = 9_223_372_036_854_775_807n;

function rulePatch(values: StallRuleEdit["values"]): StallRuleChanges | null {
  const { stall, consignment, stall_price, consignment_price, quantity } = values;
  if ([stall_price, consignment_price].some((text) => text && (!/^(0|[1-9][0-9]{0,18})$/.test(text) || BigInt(text) > maxGold))
    || quantity && (!/^(0|[1-9][0-9]{0,9})$/.test(quantity) || Number(quantity) > maxQuantity)) return null;
  return {
    stall: stall ? stall === "yes" : undefined,
    consignment: consignment ? consignment === "yes" : undefined,
    stall_price: stall_price || undefined,
    consignment_price: consignment_price || undefined,
    quantity: quantity ? Number(quantity) : undefined,
  };
}

function displayValue(value: boolean | number | string | null | undefined, locale: Locale) {
  if (typeof value === "boolean") return stallRuleFlag(value, locale);
  if (typeof value === "string") return stallRuleGold(value, locale);
  return value?.toLocaleString(locale) ?? "—";
}

export function ReviewStallRules({ edit, character, blocked, modelWide, stale, returnFocus, update, confirm }: {
  edit: StallRuleEdit | null; character: Character; blocked: boolean; update: (edit: StallRuleEdit | null) => void;
  modelWide?: boolean; stale?: boolean; returnFocus?: () => HTMLElement | null;
  confirm: (changes: StallRuleChanges) => void;
}) {
  const t = useCopy(stallCopy);
  const locale = useLocale();
  const changes = edit ? rulePatch(edit.values) : null;
  const changedFields = fields.filter((field) => changes?.[field] !== undefined);
  const canChange = edit && changedFields.every((field) => edit.rows.every((row) => row[field] !== null));
  const changedCount = edit?.rows.filter((row) => changedFields.some((field) => row[field] !== changes?.[field])).length ?? 0;
  return <Dialog.Root open={edit !== null} onOpenChange={(open) => { if (!open) update(null); }}>
    <Dialog.Portal>
      <Dialog.Backdrop className="pin-backdrop" />
      <Dialog.Popup className="panel pin-dialog stack" finalFocus={returnFocus}>
        <Dialog.Title>{t("review")}</Dialog.Title>
        {edit && <>
          <Dialog.Description>{t("reviewTarget", { count: edit.rows.length.toLocaleString(locale), name: character.name, server: character.server })}</Dialog.Description>
          {modelWide && <p>{t("ruleHelp")}</p>}
          {stale && <p role="status">{t("inventoryRuleChanged")}</p>}
          <div className="actions">{fields.map((field) => {
            const disabled = blocked || stale || edit.rows.some((row) => row[field] === null);
            const value = edit.values[field] ?? "";
            const set = (text: string) => update({ ...edit, values: { ...edit.values, [field]: text } });
            return <label key={field}>{t(field)}{" "}{field === "stall" || field === "consignment" ? (
              <select value={value} disabled={disabled} onChange={(event) => set(event.target.value)}>
                <option value="">{t("keep")}</option><option value="yes">{t("yes")}</option><option value="no">{t("no")}</option>
              </select>
            ) : <input type="text" inputMode="numeric" maxLength={field === "quantity" ? 10 : 19}
              placeholder={t("keep")} value={value} disabled={disabled} onChange={(event) => set(event.target.value)} />}</label>;
          })}</div>
          {changes === null && <p role="alert">{t("amountError")}</p>}
          {changedCount > 0 && <p>{t(changedCount === 1 ? "changedOne" : "changedMany", { count: changedCount.toLocaleString(locale) })}</p>}
          <ul>{edit.rows.slice(0, 8).map((row) => <li key={row.id}>{stallRuleLabel(row, locale)} ({row.id})
            {changedFields.map((field) => ` · ${t("change", { field: t(field), before: displayValue(row[field], locale), after: displayValue(changes?.[field], locale) })}`)}
          </li>)}</ul>
          {edit.rows.length > 8 && <p>{t("remaining", { count: (edit.rows.length - 8).toLocaleString(locale) })}</p>}
          <div className="actions">
            <Button disabled={blocked || stale || !canChange || !changedCount} onClick={() => { if (changes) confirm(changes); }}>{t("confirm")}</Button>
            <Dialog.Close render={<Button variant="outline" />}>{t("cancel")}</Dialog.Close>
          </div>
        </>}
      </Dialog.Popup>
    </Dialog.Portal>
  </Dialog.Root>;
}
