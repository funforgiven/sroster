import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { api, post, type Character } from "./lib/api";
import { useLocale } from "./lib/locale";

const statuses: Record<string, string> = {
  queued: "Waiting for phBot.",
  dispatched: "Waiting for the game to confirm the donation.",
  done: "The game confirmed the donation.",
  failed: "The donation was rejected.",
  cancelled: "The donation was cancelled before dispatch.",
  expired: "The donation expired before dispatch.",
  unconfirmed: "The donation could not be confirmed. Check your SP and guild points in phBot.",
  unavailable: "This donation receipt is unavailable.",
};

type Review = {
  request_id: string;
  parameters: { guild: string; expected_revision: string; skill_points: number };
};

export function GuildDonation({ id, csrf, character }: { id: string; csrf: string; character: Character }) {
  const locale = useLocale();
  const cache = useQueryClient();
  const [amount, setAmount] = useState("");
  const [review, setReview] = useState<Review | null>(null);
  const [receipt, setReceipt] = useState<string | null>(null);
  const path = `/api/characters/${encodeURIComponent(id)}/commands`;
  const key = ["commands", id];
  const statusFor = (commands: { id: string; status: string }[] | undefined) =>
    commands?.find((command) => command.id === receipt)?.status;
  const history = useQuery({
    queryKey: [...key, receipt],
    queryFn: () => api<{ commands: { id: string; status: string }[] }>(`${path}?id=${encodeURIComponent(receipt ?? "")}`),
    meta: { characterAccess: true },
    enabled: receipt !== null,
    refetchInterval: (query) => {
      const status = statusFor(query.state.data?.commands);
      return receipt && (status === "queued" || status === "dispatched" || !query.state.data) ? 2000 : false;
    },
  });
  const submit = useMutation({
    mutationFn: (item: Review) => post<{ id: string }>(path, csrf, { action: "donate_guild_gp", ...item }),
    onSuccess: async ({ id }) => {
      setReceipt(id);
      setReview(null);
      setAmount("");
      await cache.invalidateQueries({ queryKey: key });
    },
  });
  const frame = character.online ? character.guild_donation : undefined;
  const skillPoints = Number(amount);
  const valid = !!frame && /^[1-9][0-9]*$/.test(amount) && Number.isSafeInteger(skillPoints) && skillPoints <= frame.available_sp;
  const status = statusFor(history.data?.commands) ?? (history.isSuccess ? "unavailable" : undefined);
  const waiting = receipt !== null && (!status || status === "queued" || status === "dispatched");
  const canReview = valid && !waiting && !submit.isPending;
  const current = review && valid && !waiting && frame && frame.revision === review.parameters.expected_revision
    && frame.guild === review.parameters.guild && skillPoints === review.parameters.skill_points;
  return <section className="panel">
    <h2>Donate GP</h2>
    {frame ? <form className="actions" onSubmit={(event) => {
      event.preventDefault();
      if (!frame || !canReview || review) return;
      submit.reset();
      setReview({ request_id: crypto.randomUUID(),
        parameters: { guild: frame.guild, expected_revision: frame.revision, skill_points: skillPoints } });
    }}>
      <label>Skill points <input type="text" inputMode="numeric" maxLength={10}
        value={amount} disabled={waiting || submit.isPending || review !== null}
        onChange={(event) => setAmount(event.target.value)} /></label>
      <span>{frame.available_sp.toLocaleString(locale)} SP available</span>
      {review === null && <Button type="submit" variant="outline" disabled={!canReview}>Review donation</Button>}
    </form> : <p>Waiting for an eligible guild and SP report.</p>}
    {review && <div className="actions">
      <p role="status">{submit.isPending ? "Sending reviewed donation…" : current
        ? `Spend ${review.parameters.skill_points.toLocaleString(locale)} SP from ${character.name} to donate to ${review.parameters.guild}?`
        : "The reviewed guild or available SP changed. Review the donation again."}</p>
      <Button type="button" disabled={!current || submit.isPending} onClick={() => { if (current) submit.mutate(review); }}>Confirm donation</Button>
      <Button type="button" variant="outline" disabled={submit.isPending} onClick={() => {
        submit.reset();
        setReview(null);
      }}>Cancel</Button>
    </div>}
    {submit.error && <p role="alert">{submit.error.message}</p>}
    {history.error && <p role="alert">{history.error.message}</p>}
    {receipt && <p role="status">{status ? statuses[status] : "Waiting for the donation receipt."}</p>}
  </section>;
}
