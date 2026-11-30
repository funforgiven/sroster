import { Dialog } from "@base-ui/react/dialog";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { Button } from "./components/ui/button";
import { api, post } from "./lib/api";
import { useSession } from "./lib/session";

const path = "/api/account/delete";
const verificationPath = `${path}/verify`;

export function AccountDeletion() {
  const session = useSession();
  const client = useQueryClient();
  const [open, setOpen] = useState(false);
  const [confirm, setConfirm] = useState("");
  const csrf = session.data?.csrf_token ?? "";
  const disabled = !csrf || !!session.data?.user?.locked;
  const verification = useQuery({
    queryKey: ["account-deletion-proof"],
    queryFn: () => api<{ verified_until: number | null }>(verificationPath),
    enabled: !disabled,
    refetchInterval: (query) => {
      const until = query.state.data?.verified_until;
      return until
        ? Math.max(1000, Math.min(30000, until * 1000 - Date.now()))
        : false;
    },
  });
  const verify = useMutation({
    mutationFn: () => post<{ authorization_url: string }>(verificationPath, csrf),
    onSuccess: ({ authorization_url }) => window.location.assign(authorization_url),
  });
  const remove = useMutation({
    mutationFn: () => post<void>(path, csrf, { confirmation: confirm }),
    onSuccess: () => {
      client.clear();
      window.location.replace("/");
    },
    onError: () => void verification.refetch(),
  });
  const verified = !disabled && !!verification.data?.verified_until;
  const returnedUnverified =
    new URLSearchParams(window.location.search).get("delete_verification") === "failed";
  return (
    <section className="panel">
      <h2>Delete your Sroster account</h2>
      <p>
        Delete your profile, owned characters and history, notes, settings, and
        installations. This ends all your Sroster sessions and revokes access
        through your shares. You can sign in again with your provisioned ZITADEL
        account to start with a new Sroster profile.
      </p>
      {session.data?.user?.locked && <p>Unlock your dashboard to continue.</p>}
      {returnedUnverified && !verified && (
        <p role="alert">ZITADEL did not verify this account. Try again with the same identity.</p>
      )}
      {verification.error && <p role="alert">{verification.error.message}</p>}
      {verify.error && <p role="alert">{verify.error.message}</p>}
      {verified ? (
        <Dialog.Root
          open={open}
          onOpenChange={(next) => {
            if (remove.isPending) return;
            setOpen(next);
            setConfirm("");
            remove.reset();
          }}
        >
          <p role="status">Identity verified. You have five minutes to confirm deletion.</p>
          <Dialog.Trigger render={<Button variant="destructive" />}>
            Delete account
          </Dialog.Trigger>
          <Dialog.Portal>
            <Dialog.Backdrop className="pin-backdrop" />
            <Dialog.Popup className="panel pin-dialog">
              <Dialog.Title>Delete your Sroster account?</Dialog.Title>
              <Dialog.Description>
                This permanently removes your active Sroster data. Earlier
                recovery backups may contain copies until they expire.
              </Dialog.Description>
              <form
                className="stack"
                onSubmit={(event) => {
                  event.preventDefault();
                  if (confirm === "DELETE" && verified && !remove.isPending) remove.mutate();
                }}
              >
                <label>
                  Type DELETE to confirm
                  <input
                    value={confirm}
                    onChange={(event) => setConfirm(event.target.value)}
                    autoComplete="off"
                    spellCheck={false}
                    disabled={remove.isPending}
                    required
                  />
                </label>
                {remove.error && <p role="alert">{remove.error.message}</p>}
                <div className="actions">
                  <Dialog.Close render={<Button type="button" variant="outline" disabled={remove.isPending} />}>
                    Cancel
                  </Dialog.Close>
                  <Button
                    type="submit"
                    variant="destructive"
                    disabled={confirm !== "DELETE" || remove.isPending}
                  >
                    {remove.isPending ? "Deleting account…" : "Permanently delete account"}
                  </Button>
                </div>
              </form>
            </Dialog.Popup>
          </Dialog.Portal>
        </Dialog.Root>
      ) : (
        <Button variant="outline" disabled={disabled || verify.isPending || verification.isPending} onClick={() => verify.mutate()}>
          Verify with ZITADEL
        </Button>
      )}
    </section>
  );
}
