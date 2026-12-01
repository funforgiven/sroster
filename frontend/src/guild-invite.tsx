import { useState } from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { post, type Character, type GuildInviteChoice } from "./lib/api";
import { useCommandReceipt } from "./lib/command-receipt";
import { useCopy } from "./lib/locale";
import { guildInviteCopy, guildReceiptKey } from "./lib/social-action-copy";
import { RequestErrorText } from "./request-error-text";

type Review = { request_id: string; parameters: GuildInviteChoice & { guild: string } };

export function GuildInvite({ id, csrf, character }: { id: string; csrf: string; character: Character }) {
  const t = useCopy(guildInviteCopy);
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
    <h2>{t("title")}</h2>
    {frame && frame.choices.length > 0 && <form className="actions" onSubmit={(event) => {
      event.preventDefault();
      if (!choice || !frame || review || waiting) return;
      submit.reset();
      setReview({ request_id: crypto.randomUUID(), parameters: { ...choice, guild: frame.guild } });
    }}>
      <label>{t("nearbyPlayer")} <select value={choice ? player : ""} disabled={!!review || waiting || submit.isPending}
        onChange={(event) => setPlayer(event.target.value)}>
        <option value="">{t("choosePlayer")}</option>
        {frame.choices.map((entry) => <option key={entry.player} value={entry.player}>{entry.player}</option>)}
      </select></label>
      {!review && <Button type="submit" variant="outline" disabled={!choice || waiting}>{t("review")}</Button>}
    </form>}
    {frame?.choices.length === 0 && <p>{t("noChoices")}</p>}
    {review && <div className="actions">
      <p role="status">{submit.isPending ? t("sending") : current
        ? t("prompt", { player: review.parameters.player, guild: review.parameters.guild, character: character.name })
        : t("changed")}</p>
      <Button type="button" disabled={!current || submit.isPending}
        onClick={() => { if (current) submit.mutate(review); }}>{t("confirm")}</Button>
      <Button type="button" variant="outline" disabled={submit.isPending} onClick={() => {
        setReview(null);
        submit.reset();
      }}>{t("cancel")}</Button>
    </div>}
    {submit.error && <p role="alert"><RequestErrorText error={submit.error} /></p>}
    {receiptError && <p role="alert"><RequestErrorText error={receiptError} /></p>}
    {receipt && <p role="status">{t(guildReceiptKey(status))}</p>}
  </section>;
}
