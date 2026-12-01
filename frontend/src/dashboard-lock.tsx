import { Dialog } from "@base-ui/react/dialog";
import { useState, type FormEvent } from "react";
import { Lock, LockOpen } from "lucide-react";
import { useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { accountCopy } from "./lib/account-copy";
import { post, type Session } from "./lib/api";
import { useCopy } from "./lib/locale";
import { shellCopy } from "./lib/shell-copy";
import { RequestErrorText } from "./request-error-text";

export function DashboardLock({
  user,
  csrf,
  compact = false,
}: {
  user: NonNullable<Session["user"]>;
  csrf: string;
  compact?: boolean;
}) {
  const copy = useCopy(shellCopy);
  const t = useCopy(accountCopy);
  const [open, setOpen] = useState(false);
  const [removing, setRemoving] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<Error | "pin_mismatch" | null>(null);
  const client = useQueryClient();
  const action = user.locked
    ? "unlock"
    : !user.pin_configured
      ? "setup"
      : removing
        ? "remove"
        : "lock";
  const title = {
    unlock: copy("unlock"),
    setup: t("setupLock"),
    remove: t("removePin"),
    lock: copy("lock"),
  }[action];
  const help = {
    setup: t("setupLockHelp"),
    unlock: t("unlockHelp"),
    remove: t("removePinHelp"),
    lock: t("lockHelp"),
  }[action];
  const triggerLabel = copy(user.locked ? "unlock" : "lock");
  const LockIcon = user.locked ? LockOpen : Lock;
  async function submit(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    const form = e.currentTarget;
    const values = new FormData(form);
    const pin = values.get("pin");
    if (action === "setup" && pin !== values.get("repeat")) {
      setError("pin_mismatch");
      return;
    }
    setBusy(true);
    setError(null);
    try {
      const path = {
        unlock: "unlock",
        setup: "lock/setup",
        remove: "lock/remove",
        lock: "lock",
      }[action];
      await post(
        "/api/session/" + path,
        csrf,
        action === "lock" ? {} : { pin },
      );
      form.reset();
      await client.invalidateQueries({ queryKey: ["session"] });
      setOpen(false);
      setRemoving(false);
    } catch (err) {
      setError(err instanceof Error ? err : new Error(String(err)));
    } finally {
      setBusy(false);
    }
  }
  return (
    <Dialog.Root
      open={open}
      onOpenChange={(next) => {
        if (busy) return;
        setOpen(next);
        setError(null);
        setRemoving(false);
      }}
    >
      <Dialog.Trigger render={<Button variant="outline" aria-label={triggerLabel} title={compact ? triggerLabel : undefined}
        className={compact ? "dashboard-tool" : undefined} />}>
        {compact ? <LockIcon aria-hidden="true" /> : triggerLabel}
      </Dialog.Trigger>
      <Dialog.Portal>
        <Dialog.Backdrop className="pin-backdrop" />
        <Dialog.Popup className="panel pin-dialog">
          <Dialog.Title>{title}</Dialog.Title>
          <Dialog.Description>{help}</Dialog.Description>
          <form className="stack" onSubmit={submit} key={action}>
            {action !== "lock" && (
              <label>
                {action === "setup" ? t("newPin") : "PIN"}
                <input
                  name="pin"
                  required
                  type="password"
                  inputMode="numeric"
                  pattern="[0-9]{4,8}"
                  minLength={4}
                  maxLength={8}
                  autoComplete={action === "setup" ? "new-password" : "off"}
                />
              </label>
            )}
            {action === "setup" && (
              <label>
                {t("confirmPin")}
                <input
                  name="repeat"
                  required
                  type="password"
                  inputMode="numeric"
                  pattern="[0-9]{4,8}"
                  minLength={4}
                  maxLength={8}
                  autoComplete="new-password"
                />
              </label>
            )}
            {error && <p role="alert" lang={error === "pin_mismatch" ? undefined : "en"}>
              {error === "pin_mismatch" ? t("pinMismatch") : <RequestErrorText error={error} />}
            </p>}
            <div className="actions">
              <Button type="submit" disabled={busy}>
                {action === "setup" ? t("createPin") : title}
              </Button>
              {action === "lock" && (
                <Button
                  variant="outline"
                  type="button"
                  disabled={busy}
                  onClick={() => setRemoving(true)}
                >
                  {t("removePin")}
                </Button>
              )}
              <Dialog.Close
                render={
                  <Button variant="outline" disabled={busy} type="button" />
                }
              >
                {t("cancel")}
              </Dialog.Close>
            </div>
          </form>
        </Dialog.Popup>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
