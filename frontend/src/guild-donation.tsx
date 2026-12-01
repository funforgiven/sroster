import { useState } from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { post, type Character } from "./lib/api";
import { useCommandReceipt } from "./lib/command-receipt";
import { useCopy, useLocale } from "./lib/locale";
import { guildDonationCopy, guildReceiptKey } from "./lib/social-action-copy";
import { RequestErrorText } from "./request-error-text";

type Review = {
  request_id: string;
  parameters: { guild: string; expected_revision: string; skill_points: number };
};

export function GuildDonation({ id, csrf, character }: { id: string; csrf: string; character: Character }) {
  const locale = useLocale();
  const t = useCopy(guildDonationCopy);
  const cache = useQueryClient();
  const [amount, setAmount] = useState("");
  const [review, setReview] = useState<Review | null>(null);
  const [receipt, setReceipt] = useState<string | null>(null);
  const path = `/api/characters/${encodeURIComponent(id)}/commands`;
  const key = ["commands", id];
  const { status, waiting, error: receiptError } = useCommandReceipt(id, receipt);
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
  const canReview = valid && !waiting && !submit.isPending;
  const current = review && valid && !waiting && frame && frame.revision === review.parameters.expected_revision
    && frame.guild === review.parameters.guild && skillPoints === review.parameters.skill_points;
  return <section className="panel">
    <h2>{t("title")}</h2>
    {frame ? <form className="actions" onSubmit={(event) => {
      event.preventDefault();
      if (!frame || !canReview || review) return;
      submit.reset();
      setReview({ request_id: crypto.randomUUID(),
        parameters: { guild: frame.guild, expected_revision: frame.revision, skill_points: skillPoints } });
    }}>
      <label>{t("skillPoints")} <input type="text" inputMode="numeric" maxLength={10}
        value={amount} disabled={waiting || submit.isPending || review !== null}
        onChange={(event) => setAmount(event.target.value)} /></label>
      <span>{t("available", { count: frame.available_sp.toLocaleString(locale) })}</span>
      {review === null && <Button type="submit" variant="outline" disabled={!canReview}>{t("review")}</Button>}
    </form> : <p>{t("noReport")}</p>}
    {review && <div className="actions">
      <p role="status">{submit.isPending ? t("sending") : current
        ? t("prompt", { count: review.parameters.skill_points.toLocaleString(locale),
          character: character.name, guild: review.parameters.guild })
        : t("changed")}</p>
      <Button type="button" disabled={!current || submit.isPending} onClick={() => { if (current) submit.mutate(review); }}>{t("confirm")}</Button>
      <Button type="button" variant="outline" disabled={submit.isPending} onClick={() => {
        submit.reset();
        setReview(null);
      }}>{t("cancel")}</Button>
    </div>}
    {submit.error && <p role="alert"><RequestErrorText error={submit.error} /></p>}
    {receiptError && <p role="alert"><RequestErrorText error={receiptError} /></p>}
    {receipt && <p role="status">{t(guildReceiptKey(status))}</p>}
  </section>;
}
