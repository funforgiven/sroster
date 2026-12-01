import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { accountCopy } from "./lib/account-copy";
import { api } from "./lib/api";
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
const key = ["browser-sessions"];
export function BrowserSessions() {
  const t = useCopy(accountCopy);
  const locale = useLocale();
  const time = (seconds: number) => new Date(seconds * 1000).toLocaleString(locale);
  const session = useSession();
  const client = useQueryClient();
  const list = useQuery({
    queryKey: key,
    queryFn: () => api<{ sessions: BrowserSession[] }>(path),
    refetchInterval: 15000,
  });
  const end = useMutation({
    mutationFn: (target: string) =>
      api<{ signed_out: number }>(`${path}/${target}`, {
        method: "DELETE",
        headers: { "X-CSRF-Token": session.data?.csrf_token ?? "" },
      }),
    onSettled: () => client.invalidateQueries({ queryKey: key }),
  });
  const disabled =
    end.isPending || !session.data?.csrf_token || !!session.data.user?.locked;
  const sessions = list.data?.sessions ?? [];
  return (
    <section className="panel" aria-label={t("sessions")}>
      <h2>{t("sessions")}</h2>
      {list.isPending && <p role="status">{t("loadingSessions")}</p>}
      {list.error && <p role="alert"><RequestErrorText error={list.error} /></p>}
      <ul aria-label={t("signedInBrowsers")}>
        {sessions.map((s) => (
          <li className="row" key={s.id}>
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
              <Button
                variant="outline"
                disabled={disabled}
                onClick={() => end.mutate(s.id)}
              >
                {t("signOutSession")}
              </Button>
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
