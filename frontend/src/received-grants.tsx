import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { api } from "./lib/api";
import { grantAccessLabel, grantPermissionSummary, type GrantPermission } from "./lib/grant-permissions";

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
export default function ReceivedGrants() {
  const query = useQuery({
    queryKey: ["received-grants"],
    meta: { characterAccess: true },
    queryFn: () => api<{ grants: Grant[] }>("/api/grants/received"),
    refetchInterval: (q) => {
      const now = Date.now();
      const delay = q.state.data?.grants.reduce(
        (ms, g) =>
          g.expires_at === null ? ms : Math.min(ms, g.expires_at * 1000 - now),
        10000,
      );
      return Math.max(1000, delay ?? 10000);
    },
  });
  return (
    <section className="panel" aria-label="Shared with you">
      <h2>Shared with you</h2>
      {query.isPending ? (
        <p role="status">Loading shared characters…</p>
      ) : query.error ? (
        <p role="alert">{query.error.message}</p>
      ) : query.data.grants.length === 0 ? (
        <p>No one is sharing characters with you.</p>
      ) : (
        <ul>
          {query.data.grants.map((grant) => (
            <li key={grant.id}>
              <strong>{grant.owner}</strong> ·{" "}
              {grantAccessLabel(grant.access, grant.permissions)}
              {!!grant.permissions?.length && <><br /><small>{grantPermissionSummary(grant.permissions)}</small></>}
              {grant.server && <> · {grant.server}</>}
              <p>
                {grant.scope === "all_accounts"
                  ? "All current and future Silkroad accounts"
                  : grant.scope === "account"
                    ? "Whole account, including future characters"
                    : "Selected character"}
                {grant.expires_at !== null && (
                  <>
                    {" "}
                    · Expires{" "}
                    {new Date(grant.expires_at * 1000).toLocaleString()}
                  </>
                )}
              </p>
              {grant.characters.length ? (
                <ul>
                  {grant.characters.map((c) => (
                    <li key={c.id}>
                      <Link to="/characters/$id" params={{ id: String(c.id) }}>
                        {c.name}
                        {c.server && ` · ${c.server}`}
                      </Link>
                    </li>
                  ))}
                </ul>
              ) : (
                <p>No current characters.</p>
              )}
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
