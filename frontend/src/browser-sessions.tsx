import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { accountCopy } from "./lib/account-copy";
import { api, readableQueryData } from "./lib/api";
import { useLiveView } from "./lib/live-views";
import { useCopy, useLocale } from "./lib/locale";
import { useSession } from "./lib/session";
import { RequestErrorText } from "./request-error-text";

interface BrowserSession {
  id: string;
  device: string | null;
  started: number | null;
  last_used: number | null;
  expires: number;
  current: boolean;
}
const path = "/api/account/sessions";
export function BrowserSessions() {
  const t = useCopy(accountCopy);
  const locale = useLocale();
  const time = (seconds: number) => new Date(seconds * 1000).toLocaleString(locale);
  const session = useSession();
  const client = useQueryClient();
  const scope = session.data?.cache_scope ?? null;
  const signedIn = !!session.data?.user && scope !== null;
  const key = ["browser-sessions", scope];
  const live = useLiveView({ topic: "browser_sessions" }, key, signedIn);
  const list = useQuery({
    queryKey: key,
    queryFn: ({ signal }) => api<{ sessions: BrowserSession[] }>(path, { signal, cacheScope: scope }),
    enabled: signedIn,
    refetchInterval: signedIn && !live ? 15000 : false,
    refetchOnWindowFocus: !live,
  });
  const end = useMutation({
    mutationFn: (target: string) =>
      api<{ signed_out: number }>(`${path}/${target}`, {
        cacheScope: scope,
        method: "DELETE",
        headers: { "X-CSRF-Token": session.data?.csrf_token ?? "" },
      }),
    onSettled: () => {
      if (!live) return client.invalidateQueries({ queryKey: key, exact: true });
    },
  });
  const disabled =
    !signedIn || end.isPending || !session.data?.csrf_token || !!session.data.user?.locked;
  const data = signedIn ? readableQueryData(list) : undefined;
  const sessions = data?.sessions ?? [];
  return (
    <section className="panel" aria-label={t("sessions")}>
      <h2>{t("sessions")}</h2>
      {list.isPending && <p role="status">{t("loadingSessions")}</p>}
      {!data && list.error && <p role="alert"><RequestErrorText error={list.error} /></p>}
      <ul className="divided-list" aria-label={t("signedInBrowsers")}>
        {sessions.map((s) => (
          <li className="list-row list-row-center" key={s.id}>
            <div>
              <strong lang={s.device ? "en" : undefined}>{s.device ?? t("unknownBrowser")}</strong>
              {s.current && ` · ${t("currentBrowser")}`}
              <br />
              <small>
                {s.started !== null && <>{t("signedInAt", { time: time(s.started) })} · </>}
                {s.last_used !== null && <>{t("lastUsedAt", { time: time(s.last_used) })} · </>}
                {t("expiresAt", { time: time(s.expires) })}
              </small>
            </div>
            {!s.current && (
              <div className="actions">
                <Button
                  variant="outline"
                  size="sm"
                  disabled={disabled}
                  onClick={() => end.mutate(s.id)}
                >
                  {t("signOutSession")}
                </Button>
              </div>
            )}
          </li>
        ))}
      </ul>
      {sessions.some((s) => !s.current) && (
        <Button
          variant="outline"
          disabled={disabled}
          onClick={() => end.mutate("others")}
        >
          {t("signOutOthers")}
        </Button>
      )}
      {end.isSuccess && (
        <p role="status">
          {end.data.signed_out === 1
            ? t("signedOutOne")
            : t("signedOutMany", { count: end.data.signed_out.toLocaleString(locale) })}
        </p>
      )}
      {end.error && <p role="alert"><RequestErrorText error={end.error} /></p>}
    </section>
  );
}
