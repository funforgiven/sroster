import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button, buttonVariants } from "./components/ui/button";
import { accountCopy } from "./lib/account-copy";
import { api, readableQueryData } from "./lib/api";
import { useCopy } from "./lib/locale";
import { useSession } from "./lib/session";
import { shellCopy } from "./lib/shell-copy";
import { BrowserSessions } from "./browser-sessions";
import { AccountDeletion } from "./account-deletion";
import { OwnedCharacters } from "./owned-characters";
import { RequestErrorText } from "./request-error-text";

type Profile = { nickname: string; display_name: string };
type Edit = { expected: string; nickname: string };
const key = ["account-profile"];
const path = "/api/account/profile";

export function Account() {
  const t = useCopy(accountCopy);
  const shell = useCopy(shellCopy);
  const client = useQueryClient();
  const session = useSession();
  const profile = useQuery({
    queryKey: key,
    queryFn: () => api<Profile>(path),
  });
  const [draft, setDraft] = useState<Edit | null>(null);
  const save = useMutation({
    mutationFn: (edit: Edit) =>
      api<Profile>(path, {
        method: "PUT",
        headers: {
          "Content-Type": "application/json",
          "X-CSRF-Token": session.data?.csrf_token ?? "",
        },
        body: JSON.stringify(edit),
      }),
    onSuccess: async (updated) => {
      client.setQueryData(key, updated);
      setDraft(null);
      await client.invalidateQueries({ queryKey: ["session"] });
    },
    onError: () => client.invalidateQueries({ queryKey: key }),
  });
  const currentProfile = readableQueryData(profile);
  const disabled =
    !session.data?.csrf_token || !!session.data.user?.locked || save.isPending;
  return (
    <>
      <div className="page-header">
        <div>
          <h1>{shell("account")}</h1>
        </div>
      </div>
      <div className="columns">
        <section className="panel">
          <h2>{t("nickname")}</h2>
          {currentProfile && (
            <form
              className="stack"
              onSubmit={(e) => {
                e.preventDefault();
                if (draft && !disabled) save.mutate(draft);
              }}
            >
              <label>
                {t("nickname")}{" "}
                <input
                  value={draft?.nickname ?? currentProfile.nickname}
                  disabled={disabled}
                  maxLength={48}
                  onChange={(e) => {
                    save.reset();
                    setDraft({
                      nickname: e.target.value,
                      expected: draft?.expected ?? currentProfile.nickname,
                    });
                  }}
                />
              </label>
              <p>{t("nicknameHelp")}</p>
              <div className="actions">
                <Button
                  type="submit"
                  disabled={
                    disabled || !draft || draft.nickname === currentProfile.nickname
                  }
                >
                  {t("saveNickname")}
                </Button>
                {draft && (
                  <Button
                    type="button"
                    variant="outline"
                    disabled={save.isPending}
                    onClick={() => {
                      setDraft(null);
                      save.reset();
                    }}
                  >
                    {t("discardChanges")}
                  </Button>
                )}
              </div>
            </form>
          )}
          {save.isSuccess && <p role="status">{t("profileSaved")}</p>}
          {profile.isPending && <p role="status">{t("loadingProfile")}</p>}
          {!currentProfile && profile.error && <p role="alert"><RequestErrorText error={profile.error} /></p>}
          {save.error && <p role="alert"><RequestErrorText error={save.error} /></p>}
        </section>
        <BrowserSessions />
      </div>
      <div className="columns">
        <section className="panel">
          <h2>{t("yourData")}</h2>
          <p>{t("exportHelp")}</p>
          {session.data?.user && !session.data.user.locked ? (
            <a
              className={buttonVariants({ variant: "outline" })}
              href="/api/account/export"
              download="sroster-account.json"
            >
              {t("downloadData")}
            </a>
          ) : (
            <p>{t("unlockDownload")}</p>
          )}
        </section>
        <AccountDeletion />
      </div>
      <OwnedCharacters key={session.data?.cache_scope} />
    </>
  );
}
