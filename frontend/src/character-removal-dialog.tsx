import { useId, useState, type RefObject } from "react";
import { Dialog } from "@base-ui/react/dialog";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { accountCopy, deletionWord } from "./lib/account-copy";
import { post } from "./lib/api";
import { characterRemovalRequest, ownedCharactersKey, ownedCharactersPath, type DeleteMode, type OwnedCharacter } from "./lib/character-removal";
import { useCopy, useLocale } from "./lib/locale";
import { useSession } from "./lib/session";
import { RequestErrorText } from "./request-error-text";

const modes = ["delete", "delete_and_ignore"] as const;

export function CharacterRemovalDialog({
  selection, initialMode = null, finalFocus, onDismiss, onRemoved,
}: {
  selection: readonly OwnedCharacter[] | null;
  initialMode?: DeleteMode | null;
  finalFocus: RefObject<HTMLElement | null>;
  onDismiss: () => void;
  onRemoved: (ids: number[], mode: DeleteMode) => void | Promise<void>;
}) {
  const t = useCopy(accountCopy);
  const locale = useLocale();
  const session = useSession(false).data;
  const client = useQueryClient();
  const modeField = useId();
  const [pickedMode, setPickedMode] = useState<DeleteMode | null>(null);
  const [confirmation, setConfirmation] = useState("");
  const csrf = session?.csrf_token ?? "";
  const scope = session?.cache_scope;
  const allowed = !!scope && !!csrf && !!session?.user && !session.user.locked;
  const key = ownedCharactersKey(scope);
  const remove = useMutation({
    mutationFn: (payload: NonNullable<ReturnType<typeof characterRemovalRequest>>) =>
      post<void>(`${ownedCharactersPath}/delete`, csrf, payload, { cacheScope: scope }),
    onSuccess: async (_, { characters: ids, mode }) => {
      const removed = new Set(ids);
      await client.cancelQueries({ queryKey: key });
      client.setQueryData<OwnedCharacter[]>(key, (current) => current?.filter(({ id }) => !removed.has(id)));
      setPickedMode(null);
      setConfirmation("");
      await onRemoved(ids, mode);
      void client.resetQueries({ predicate: (query) => query.meta?.characterAccess === true });
      void client.invalidateQueries({ queryKey: ["party"] });
      void client.invalidateQueries({ queryKey: ["admissions"] });
    },
    onError: () => { void client.invalidateQueries({ queryKey: key }); },
  });
  const rows = selection ?? [];
  const mode = initialMode ?? pickedMode;
  const disabled = !allowed || remove.isPending;
  const payload = characterRemovalRequest(rows, mode, confirmation);
  const ignores = mode === "delete_and_ignore";
  const question = initialMode === null
    ? t("removeOne")
    : rows.length === 1
      ? t(ignores ? "ignoreOne" : "deleteOne")
      : t(ignores ? "ignoreMany" : "deleteMany", { count: rows.length.toLocaleString(locale) });

  return (
    <Dialog.Root open={selection !== null} onOpenChange={(open, details) => {
      if (open) return;
      if (remove.isPending) {
        details.cancel();
        return;
      }
      setPickedMode(null);
      setConfirmation("");
      remove.reset();
      onDismiss();
    }}>
      <Dialog.Portal>
        <Dialog.Backdrop className="pin-backdrop" />
        <Dialog.Popup className="panel pin-dialog" finalFocus={finalFocus}>
          <Dialog.Title>{question}</Dialog.Title>
          <Dialog.Description>{t("characterDeletion")} {t("characterRetention")}</Dialog.Description>
          <ul className="max-h-36 overflow-auto">
            {rows.map(({ id, server, name }) => <li key={id}>{server} · {name}</li>)}
          </ul>
          <form className="stack" onSubmit={(event) => {
            event.preventDefault();
            if (payload && !disabled) remove.mutate(payload);
          }}>
            {initialMode === null && <fieldset disabled={disabled} className="stack">
              <legend>{t("removalMode")}</legend>
              {modes.map((choice) => <label className="checkbox-option" key={choice}>
                <input type="radio" name={modeField} checked={mode === choice} onChange={() => {
                  setPickedMode(choice);
                  setConfirmation("");
                  remove.reset();
                }} />
                {t(choice === "delete" ? "delete" : "deleteAndIgnore")}
              </label>)}
            </fieldset>}
            {mode && <>
              <p>{t(ignores ? "characterIgnore" : "characterRejoin")}</p>
              <label>
                {t("confirmDelete", { word: deletionWord })}
                <input required value={confirmation} disabled={disabled}
                  autoComplete="off" spellCheck={false}
                  onChange={(event) => setConfirmation(event.currentTarget.value)} />
              </label>
            </>}
            {!allowed && <p role="status">{t("unlockContinue")}</p>}
            {remove.error && <p role="alert"><RequestErrorText error={remove.error} /></p>}
            <div className="actions">
              <Dialog.Close render={<Button type="button" variant="outline" disabled={remove.isPending} />}>
                {t("cancel")}
              </Dialog.Close>
              <Button type="submit" variant="destructive" disabled={disabled || !payload}>
                {remove.isPending ? t("deleting") : t(ignores ? "deleteAndIgnore" : "delete")}
              </Button>
            </div>
          </form>
        </Dialog.Popup>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
