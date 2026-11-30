import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { api } from "./lib/api";
import { useSession } from "./lib/session";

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
const time = (seconds: number) => new Date(seconds * 1000).toLocaleString();

export function BrowserSessions() {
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
    <section className="panel" aria-label="Browser sessions">
      <h2>Browser sessions</h2>
      {list.isPending && <p role="status">Loading sessions…</p>}
      {list.error && <p role="alert">{list.error.message}</p>}
      <ul aria-label="Signed-in browsers">
        {sessions.map((s) => (
          <li className="row" key={s.id}>
            <div>
              <strong>{s.device ?? "Unknown browser"}</strong>
              {s.current && " · This browser"}
              <br />
              <small>
                {s.started !== null && <>Signed in {time(s.started)} · </>}
                {s.last_used !== null && <>Last used {time(s.last_used)} · </>}
                Expires {time(s.expires)}
              </small>
            </div>
            {!s.current && (
              <Button
                variant="outline"
                disabled={disabled}
                onClick={() => end.mutate(s.id)}
              >
                Sign out this session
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
          Sign out all other browsers
        </Button>
      )}
      {end.isSuccess && (
        <p role="status">
          {end.data.signed_out === 1
            ? "Signed out one browser."
            : `Signed out ${end.data.signed_out} browsers.`}
        </p>
      )}
      {end.error && <p role="alert">{end.error.message}</p>}
    </section>
  );
}
