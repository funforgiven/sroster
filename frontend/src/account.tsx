import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button, buttonVariants } from "./components/ui/button";
import { PageTour } from "./guided-tours";
import { api } from "./lib/api";
import { useSession } from "./lib/session";
import { BrowserSessions } from "./browser-sessions";
import { AccountDeletion } from "./account-deletion";
import { OwnedCharacters } from "./owned-characters";

type Profile = { nickname: string; display_name: string };
type Edit = { expected: string; nickname: string };
const key = ["account-profile"];
const path = "/api/account/profile";

export function Account() {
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
  const disabled =
    !session.data?.csrf_token || !!session.data.user?.locked || save.isPending;
  return (
    <>
      <h1>Account</h1>
      <PageTour tour="account" />
      <section className="panel">
        <h2>Nickname</h2>
        {profile.data && (
          <form
            className="stack"
            onSubmit={(e) => {
              e.preventDefault();
              if (draft && !disabled) save.mutate(draft);
            }}
          >
            <label>
              Nickname{" "}
              <input
                value={draft?.nickname ?? profile.data.nickname}
                disabled={disabled}
                maxLength={48}
                onChange={(e) => {
                  save.reset();
                  setDraft({
                    nickname: e.target.value,
                    expected: draft?.expected ?? profile.data.nickname,
                  });
                }}
              />
            </label>
            <p>
              Friends see this name when sharing characters. Use 2–24 letters,
              digits, spaces, dots, underscores or hyphens. Clear it to use your
              ZITADEL display name.
            </p>
            <div className="actions">
              <Button
                type="submit"
                disabled={
                  disabled || !draft || draft.nickname === profile.data.nickname
                }
              >
                Save nickname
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
                  Discard changes
                </Button>
              )}
            </div>
          </form>
        )}
        {save.isSuccess && <p role="status">Nickname saved.</p>}
        {profile.isPending && <p role="status">Loading profile…</p>}
        {profile.error && <p role="alert">{profile.error.message}</p>}
        {save.error && <p role="alert">{save.error.message}</p>}
      </section>
      <BrowserSessions />
      <section className="panel">
        <h2>Your data</h2>
        <p>
          Download your profile, settings, notes, sharing records and owned
          characters’ gameplay data as one JSON file.
        </p>
        {session.data?.user && !session.data.user.locked ? (
          <a
            className={buttonVariants({ variant: "outline" })}
            href="/api/account/export"
            download="sroster-account.json"
          >
            Download my data
          </a>
        ) : (
          <p>Unlock your dashboard to download your data.</p>
        )}
      </section>
      <AccountDeletion />
      <OwnedCharacters key={session.data?.cache_scope} />
    </>
  );
}
