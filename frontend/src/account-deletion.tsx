import { Dialog } from "@base-ui/react/dialog";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { Button } from "./components/ui/button";
import { accountCopy, deletionWord } from "./lib/account-copy";
import { api, post } from "./lib/api";
import { useCopy } from "./lib/locale";
import { useSession } from "./lib/session";
import { RequestErrorText } from "./request-error-text";

const path = "/api/account/delete";
const verificationPath = `${path}/verify`;

export function AccountDeletion() {
  const t = useCopy(accountCopy);
  const session = useSession();
  const client = useQueryClient();
  const [open, setOpen] = useState(false);
  const [confirm, setConfirm] = useState("");
  const csrf = session.data?.csrf_token ?? "";
  const scope = session.data?.cache_scope ?? null;
  const disabled = !scope || !csrf || !!session.data?.user?.locked;
  const verification = useQuery({
    queryKey: ["account-deletion-proof", scope],
    queryFn: ({ signal }) => api<{ verified_until: number | null }>(verificationPath, { signal, cacheScope: scope }),
    enabled: !disabled,
    refetchInterval: (query) => {
      const until = query.state.data?.verified_until;
      return until
        ? Math.max(1000, Math.min(30000, until * 1000 - Date.now()))
        : false;
    },
  });
  const verify = useMutation({
    mutationFn: () => post<{ authorization_url: string }>(verificationPath, csrf, {}, { cacheScope: scope }),
  });
  const remove = useMutation({
    mutationFn: () => post<void>(path, csrf, { confirmation: confirm }, { cacheScope: scope }),
    onError: () => void verification.refetch(),
  });
  const verified = !disabled && !!verification.data?.verified_until;
  const returnedUnverified =
    new URLSearchParams(window.location.search).get("delete_verification") === "failed";
  return (
    <section className="panel">
      <h2>{t("deleteAccountTitle")}</h2>
      <p>{t("deleteAccountHelp")}</p>
      {session.data?.user?.locked && <p>{t("unlockContinue")}</p>}
      {returnedUnverified && !verified && (
        <p role="alert">{t("verificationFailed")}</p>
      )}
      {verification.error && <p role="alert"><RequestErrorText error={verification.error} /></p>}
      {verify.error && <p role="alert"><RequestErrorText error={verify.error} /></p>}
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
          <p role="status">{t("identityVerified")}</p>
          <Dialog.Trigger render={<Button variant="destructive" />}>
            {t("deleteAccount")}
          </Dialog.Trigger>
          <Dialog.Portal>
            <Dialog.Backdrop className="pin-backdrop" />
            <Dialog.Popup className="panel pin-dialog">
              <Dialog.Title>{t("deleteAccountQuestion")}</Dialog.Title>
              <Dialog.Description>{t("accountRetention")}</Dialog.Description>
              <form
                className="stack"
                onSubmit={(event) => {
                  event.preventDefault();
                  if (confirm === deletionWord && verified && !remove.isPending) {
                    remove.mutate(undefined, {
                      onSuccess: () => {
                        client.clear();
                        window.location.replace("/");
                      },
                    });
                  }
                }}
              >
                <label>
                  {t("confirmDelete", { word: deletionWord })}
                  <input
                    value={confirm}
                    onChange={(event) => setConfirm(event.target.value)}
                    autoComplete="off"
                    spellCheck={false}
                    disabled={remove.isPending}
                    required
                  />
                </label>
                {remove.error && <p role="alert"><RequestErrorText error={remove.error} /></p>}
                <div className="actions">
                  <Dialog.Close render={<Button type="button" variant="outline" disabled={remove.isPending} />}>
                    {t("cancel")}
                  </Dialog.Close>
                  <Button
                    type="submit"
                    variant="destructive"
                    disabled={confirm !== deletionWord || remove.isPending}
                  >
                    {t(remove.isPending ? "deleting" : "permanentlyDeleteAccount")}
                  </Button>
                </div>
              </form>
            </Dialog.Popup>
          </Dialog.Portal>
        </Dialog.Root>
      ) : (
        <Button variant="outline" disabled={disabled || verify.isPending || verification.isPending}
          onClick={() => verify.mutate(undefined, {
            onSuccess: ({ authorization_url }) => window.location.assign(authorization_url),
          })}>
          {t("verifyIdentity")}
        </Button>
      )}
    </section>
  );
}
