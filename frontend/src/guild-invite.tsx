import { useState } from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { post, type Character, type GuildInviteChoice } from "./lib/api";
import { useCommandReceipt } from "./lib/command-receipt";
import { RequestErrorText } from "./request-error-text";

const statuses: Record<string, string> = {
  queued: "Waiting for phBot.",
  dispatched: "Waiting for the player to join the guild.",
  done: "The player joined the guild.",
  failed: "The invitation was rejected or timed out.",
  cancelled: "The invitation was cancelled before dispatch.",
  expired: "The invitation expired before dispatch.",
  unconfirmed: "The invitation could not be confirmed. Check the guild roster in phBot.",
  unavailable: "This invitation receipt is unavailable.",
};

type Review = { request_id: string; parameters: GuildInviteChoice & { guild: string } };

export function GuildInvite({ id, csrf, character }: { id: string; csrf: string; character: Character }) {
  const [player, setPlayer] = useState("");
  const [review, setReview] = useState<Review | null>(null);
  const [receipt, setReceipt] = useState<string | null>(null);
  const cache = useQueryClient();
  const { status, waiting, error: receiptError } = useCommandReceipt(id, receipt);
  const submit = useMutation({
    mutationFn: (draft: Review) => post<{ id: string }>(
      `/api/characters/${encodeURIComponent(id)}/commands`, csrf, { action: "invite_guild_member", ...draft },
    ),
    onSuccess: async ({ id: sent }) => {
      setReceipt(sent);
      setPlayer("");
      setReview(null);
      await cache.invalidateQueries({ queryKey: ["commands", id] });
    },
  });
  const frame = character.online ? character.guild_invite : undefined;
  const choice = frame?.choices.find((entry) => entry.player === player);
  const current = frame && review && choice && !waiting && frame.guild === review.parameters.guild
    && choice.expected_revision === review.parameters.expected_revision;
  if (!frame && !review && !receipt) return null;

  return <section className="panel">
    <h2>Guild invite</h2>
    {frame && frame.choices.length > 0 && <form className="actions" onSubmit={(event) => {
      event.preventDefault();
      if (!choice || !frame || review || waiting) return;
      submit.reset();
      setReview({ request_id: crypto.randomUUID(), parameters: { ...choice, guild: frame.guild } });
    }}>
      <label>Nearby player <select value={choice ? player : ""} disabled={!!review || waiting || submit.isPending}
        onChange={(event) => setPlayer(event.target.value)}>
        <option value="">Choose a player</option>
        {frame.choices.map((entry) => <option key={entry.player} value={entry.player}>{entry.player}</option>)}
      </select></label>
      {!review && <Button type="submit" variant="outline" disabled={!choice || waiting}>Review invitation</Button>}
    </form>}
    {frame?.choices.length === 0 && <p>No eligible nearby players reported.</p>}
    {review && <div className="actions">
      <p role="status">{submit.isPending ? "Sending invitation…" : current
        ? `Invite ${review.parameters.player} to ${review.parameters.guild} from ${character.name}?`
        : "The reviewed player or guild changed. Review the invitation again."}</p>
      <Button type="button" disabled={!current || submit.isPending}
        onClick={() => { if (current) submit.mutate(review); }}>Confirm invitation</Button>
      <Button type="button" variant="outline" disabled={submit.isPending} onClick={() => {
        setReview(null);
        submit.reset();
      }}>Cancel</Button>
    </div>}
    {submit.error && <p role="alert"><RequestErrorText error={submit.error} /></p>}
    {receiptError && <p role="alert"><RequestErrorText error={receiptError} /></p>}
    {receipt && <p role="status">{status ? statuses[status] : "Waiting for the invitation receipt."}</p>}
  </section>;
}
