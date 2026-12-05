import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { readableQueryData, api } from "./lib/api";
import { grantAccessLabel, grantPermissionSummary, type GrantPermission } from "./lib/grant-permissions";
import { useLiveView } from "./lib/live-views";
import { useCopy, useLocale } from "./lib/locale";
import { sharingCopy } from "./lib/sharing-copy";
import { RequestErrorText } from "./request-error-text";
import { CharacterListGroups } from "./roster-character-choices";

type Grant = {
  id: number;
  owner: string;
  access: "read" | "play";
  permissions?: GrantPermission[];
  scope: "character" | "account" | "all_accounts";
  server: string | null;
  expires_at: number | null;
  characters: { id: number; name: string; server?: string }[];
};
const receivedKey = ["received-grants"];

export default function ReceivedGrants() {
  const t = useCopy(sharingCopy);
  const locale = useLocale();
  const live = useLiveView({ topic: "grants_received" }, receivedKey, true);
  const query = useQuery({
    queryKey: receivedKey,
    meta: { characterAccess: true },
    queryFn: ({ signal }) => api<{ grants: Grant[] }>("/api/grants/received", { signal }),
    refetchInterval: (q) => {
      if (live) return false;
      const now = Date.now();
      const delay = q.state.data?.grants.reduce(
        (ms, g) =>
          g.expires_at === null ? ms : Math.min(ms, g.expires_at * 1000 - now),
        10000,
      );
      return Math.max(1000, delay ?? 10000);
    },
  });
  const data = readableQueryData(query);
  return (
    <section className="panel" aria-label={t("received")}>
      <h2>{t("received")}</h2>
      {!data && !query.error ? (
        <p role="status">{t("loadingReceived")}</p>
      ) : !data ? (
        <p role="alert"><RequestErrorText error={query.error} /></p>
      ) : data.grants.length === 0 ? (
        <p>{t("noReceived")}</p>
      ) : (
        <ul className="divided-list">
          {data.grants.map((grant) => (
            <li key={grant.id}>
              <strong>{grant.owner}</strong> ·{" "}
              {grantAccessLabel(locale, grant.access, grant.permissions)}
              {!!grant.permissions?.length && <><br /><small>{grantPermissionSummary(locale, grant.permissions)}</small></>}
              {grant.server && <> · {grant.server}</>}
              <p>
                {t(grant.scope === "all_accounts" ? "allAccounts" : grant.scope === "account" ? "oneAccount" : "selectedCharacter")}
                {grant.expires_at !== null && (
                  <>
                    {" · "}
                    {t("expires", { time: new Date(grant.expires_at * 1000).toLocaleString(locale) })}
                  </>
                )}
              </p>
              {grant.characters.length ? (
                <CharacterListGroups characters={grant.characters} render={(c) => (
                  <li>
                    <Link to="/characters/$id" params={{ id: String(c.id) }}>
                      {c.name}
                      {c.server && ` · ${c.server}`}
                    </Link>
                  </li>
                )} />
              ) : (
                <p>{t("noCharacters")}</p>
              )}
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
