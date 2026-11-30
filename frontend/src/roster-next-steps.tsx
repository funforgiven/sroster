import { useId, useRef } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { Button } from "./components/ui/button";
import { api, post, type Character } from "./lib/api";
import { useSession } from "./lib/session";

type NextSteps = { dismissed: boolean };
const path = "/api/preferences/next-steps";

export function RosterNextSteps({ members }: { members: readonly Character[] }) {
  const session = useSession().data;
  const scope = session?.cache_scope;
  const csrf = session?.csrf_token ?? "";
  const heading = useId();
  const section = useRef<HTMLElement>(null);
  const queryClient = useQueryClient();
  const key = ["roster-next-steps", scope];
  const state = useQuery({
    queryKey: key,
    queryFn: ({ signal }) => api<NextSteps>(path, { signal }),
    enabled: !!scope && !!session?.user,
    refetchOnMount: "always",
    refetchInterval: 30_000,
  });
  const dismiss = useMutation({
    mutationFn: () => post<NextSteps>(`${path}/dismiss`, csrf),
    onSuccess: async (next) => {
      await queryClient.cancelQueries({ queryKey: key, exact: true });
      if (section.current?.contains(document.activeElement)) {
        section.current.closest("main")?.focus({ preventScroll: true });
      }
      queryClient.setQueryData(key, next);
    },
  });
  const character = members.find((member) => member.online) ?? members[0];
  if (!session?.user || !scope || !character || state.data?.dismissed !== false) return null;
  return (
    <section className="panel" ref={section} aria-labelledby={heading}>
      <div className="row">
        <h2 id={heading}>Next steps</h2>
        <Button
          type="button" variant="ghost" className="min-h-11" aria-label="Dismiss next steps"
          disabled={!csrf || session.user.locked}
          aria-disabled={dismiss.isPending || undefined}
          onClick={() => { if (!dismiss.isPending) dismiss.mutate(); }}
        >
          Dismiss
        </Button>
      </div>
      <ul>
        <li><Link to="/alerts">Choose which alerts to receive</Link></li>
        {members.some((member) => member.access === "owner") &&
          <li><Link to="/installations" hash="chat-keys">Set up a chat key</Link></li>}
        <li><Link to="/characters/$id" params={{ id: String(character.id) }}>Open {character.name}’s overview</Link></li>
      </ul>
      {dismiss.error && <p role="alert">{dismiss.error.message}</p>}
    </section>
  );
}
