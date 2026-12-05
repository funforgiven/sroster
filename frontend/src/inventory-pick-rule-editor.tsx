import { useEffect, useState } from "react";
import { Dialog } from "@base-ui/react/dialog";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { api, readableQueryData, type Character, type Item } from "./lib/api";
import { inventoryPickCopy } from "./lib/inventory-pick-copy";
import {
  exactInventoryRule, inventoryRuleChanges, inventoryRuleFlags,
  type InventoryRuleChanges, type InventoryRuleFrame,
} from "./lib/inventory-pick-rules";
import { useCopy } from "./lib/locale";
import { useSavedItemRules } from "./lib/saved-item-rules";
import { profileLabel } from "./native-selection";
import { ProfileSaveFeedback, useProfileSave } from "./profile-settings";
import { RequestErrorText } from "./request-error-text";

type SaveRequest = {
  action: "edit_pick_rules";
  request_id: string;
  parameters: {
    profile: string;
    expected_revision: string;
    scope?: "locale_shared";
    item_ids: number[];
    changes: InventoryRuleChanges;
  };
};

export function InventoryPickRuleEditor({ id, character, csrf, canWrite, item, itemPresent, onClose, returnFocus }: {
  id: string;
  character: Character;
  csrf: string;
  canWrite: boolean;
  item: (Item & { model: number }) | null;
  itemPresent: boolean;
  onClose: () => void;
  returnFocus: () => HTMLElement | null;
}) {
  const t = useCopy(inventoryPickCopy);
  const client = useQueryClient();
  const save = useProfileSave<SaveRequest>(id, csrf, canWrite);
  const [draft, setDraft] = useState<{ revision: string; changes: InventoryRuleChanges; review: boolean }>();
  const [submittedRevision, setSubmittedRevision] = useState<string>();
  const observing = item !== null && itemPresent;
  const updates = useSavedItemRules("pick_rules", id, observing);
  const request = useQuery({
    queryKey: ["pick-rules", id, "inventory", item?.model, character.pick_rules_revision,
      character.pick_rules_source, character.pick_rules_edit, character.profile, canWrite],
    enabled: observing,
    meta: { characterAccess: true },
    queryFn: ({ signal }) => api<InventoryRuleFrame>(
      `/api/characters/${encodeURIComponent(id)}/pick-rules?q=${item?.model}&limit=1`, { signal },
    ),
    refetchInterval: ({ state }) => !updates.live && state.data?.status === "waiting" ? 3000 : false,
    refetchOnWindowFocus: !updates.live,
  });
  const data = readableQueryData(request);
  const frame = data && updates.readable(data) ? data : undefined;
  const row = item && exactInventoryRule(item, frame);
  const profile = frame?.edit_profile;
  const revision = frame?.revision;
  const editable = !!row && !!revision && !!csrf && itemPresent && canWrite && character.online
    && character.pick_rules_edit === true && updates.editable && frame != null && updates.matches(frame)
    && !!frame?.fresh && profile != null && profile === character.profile
    && revision === character.pick_rules_revision && frame.source === (character.pick_rules_source ?? null)
    && !(save.status === "done" && revision === submittedRevision);
  const changes: InventoryRuleChanges = row && draft && draft.revision === revision
    ? inventoryRuleChanges(row, draft.changes) : {};
  const changed = inventoryRuleFlags.filter((flag) => flag in changes);
  const reviewing = !!row && !!draft && draft.revision === revision && draft.review;
  const shared = frame?.source === "locale_shared";

  useEffect(() => {
    if (save.status === "done") {
      void client.invalidateQueries({ queryKey: ["pick-rules", id] });
      void client.invalidateQueries({ queryKey: ["character", id] });
    }
  }, [client, id, save.status]);

  function close() {
    setDraft(undefined);
    onClose();
  }

  function confirm() {
    if (!editable || request.error || !reviewing || !row || !revision || profile == null || !changed.length || save.blocked) return;
    save.submit({ action: "edit_pick_rules", request_id: crypto.randomUUID(), parameters: {
      profile, expected_revision: revision, scope: shared ? "locale_shared" : undefined, item_ids: [row.id], changes,
    } });
    setSubmittedRevision(revision);
    close();
  }

  return <>
    <ProfileSaveFeedback save={save} label={t("receipt")} />
    <Dialog.Root open={item !== null} onOpenChange={(open) => { if (!open) close(); }}>
      <Dialog.Portal>
        <Dialog.Backdrop className="pin-backdrop" />
        <Dialog.Popup className="panel pin-dialog stack" finalFocus={returnFocus}>
          <Dialog.Title>{t("pickRules")}</Dialog.Title>
          {item && <Dialog.Description>{item.name} · {item.model}</Dialog.Description>}
          {!itemPresent ? <p role="status">{t("moved")}</p>
            : !frame && request.error ? <p role="alert"><RequestErrorText error={request.error} /></p>
            : !frame || frame.status === "waiting" ? <p role="status">{t("waiting")}</p>
            : !row ? <p>{t("missing")}</p>
            : reviewing ? <>
              <p>{shared ? t("shared", { profile: profileLabel(profile ?? "") }) : t("personal", {
                character: character.name, server: character.server, profile: profileLabel(profile ?? ""),
              })}</p>
              <ul>{changed.map((flag) => <li key={flag}>
                {t(flag)} · {t(row[flag] ? "on" : "off")} → {t(changes[flag] ? "on" : "off")}
              </li>)}</ul>
            </> : <>
              {!editable && <p role="status">{t("readOnly")}</p>}
              <div className="stack" role="group" aria-label={t("pickRules")}>
                {inventoryRuleFlags.map((flag) => {
                  const saved = row[flag];
                  return typeof saved === "boolean"
                    ? <label key={flag}><input type="checkbox" checked={changes[flag] ?? saved}
                      disabled={!editable || save.blocked} onChange={(event) => {
                        if (revision) setDraft({ revision, changes: { ...changes, [flag]: event.target.checked }, review: false });
                      }} /> {t(flag)}</label>
                    : <span key={flag}>{t(flag)} · {t("unavailable")}</span>;
                })}
              </div>
            </>}
          <div className="actions">
            {reviewing ? <>
              <Button disabled={!editable || !!request.error || save.blocked || !changed.length} onClick={confirm}>{t("save")}</Button>
              <Button variant="outline" onClick={() => { if (draft) setDraft({ ...draft, review: false }); }}>
                {t("back")}
              </Button>
            </> : editable && <Button disabled={save.blocked || !changed.length}
              onClick={() => { if (draft) setDraft({ ...draft, review: true }); }}>{t("review")}</Button>}
            <Dialog.Close render={<Button variant="outline" />}>{t("close")}</Dialog.Close>
          </div>
        </Dialog.Popup>
      </Dialog.Portal>
    </Dialog.Root>
  </>;
}
