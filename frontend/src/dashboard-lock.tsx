import { Dialog } from "@base-ui/react/dialog";
import { useState, type FormEvent } from "react";
import { Lock, LockOpen } from "lucide-react";
import { useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { post, type Session } from "./lib/api";
import { useCopy } from "./lib/locale";
import { shellCopy } from "./lib/shell-copy";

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
  const [open, setOpen] = useState(false);
  const [removing, setRemoving] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const client = useQueryClient();
  const action = user.locked
    ? "unlock"
    : !user.pin_configured
      ? "setup"
      : removing
        ? "remove"
        : "lock";
  const title = {
    unlock: "Unlock dashboard",
    setup: "Set up dashboard lock",
    remove: "Remove dashboard PIN",
    lock: "Lock dashboard",
  }[action];
  const triggerLabel = copy(user.locked ? "unlock" : "lock");
  const LockIcon = user.locked ? LockOpen : Lock;
  async function submit(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    const form = e.currentTarget;
    const values = new FormData(form);
    const pin = values.get("pin");
    if (action === "setup" && pin !== values.get("repeat")) {
      setError("Both PINs must match.");
      return;
    }
    setBusy(true);
    setError("");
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
      setError((err as Error).message);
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
        setError("");
        setRemoving(false);
      }}
    >
      <Dialog.Trigger render={<Button variant="outline" aria-label={triggerLabel} title={compact ? triggerLabel : undefined}
        className={compact ? "dashboard-tool" : undefined} />}>
        {compact ? <LockIcon aria-hidden="true" /> : triggerLabel}
      </Dialog.Trigger>
      <Dialog.Portal>
        <Dialog.Backdrop className="pin-backdrop" />
        <Dialog.Popup className="panel pin-dialog" lang="en">
          <Dialog.Title>{title}</Dialog.Title>
          <Dialog.Description>
            {
              {
                setup:
                  "Choose a 4–8 digit PIN. This screen becomes read-only. New sign-ins will also need your PIN to make changes.",
                unlock: "Enter your PIN to enable changes in this session.",
                remove:
                  "Confirm your PIN to remove it. Other locked sessions will be signed out.",
                lock: "Keep the live dashboard visible in this session. Changes will require your PIN.",
              }[action]
            }
          </Dialog.Description>
          <form className="stack" onSubmit={submit} key={action}>
            {action !== "lock" && (
              <label>
                {action === "setup" ? "New PIN" : "PIN"}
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
                Confirm PIN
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
            {error && <p role="alert">{error}</p>}
            <div className="actions">
              <Button type="submit" disabled={busy}>
                {action === "setup" ? "Create PIN and lock" : title}
              </Button>
              {action === "lock" && (
                <Button
                  variant="outline"
                  type="button"
                  disabled={busy}
                  onClick={() => setRemoving(true)}
                >
                  Remove PIN
                </Button>
              )}
              <Dialog.Close
                render={
                  <Button variant="outline" disabled={busy} type="button" />
                }
              >
                Cancel
              </Dialog.Close>
            </div>
          </form>
        </Dialog.Popup>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
