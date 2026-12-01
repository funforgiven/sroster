import { copyFor, type Locale } from "./locale.ts";
import { socialCopy } from "./social-copy.ts";

export function taxiObservationAge(receivedAt: number | null, serverNow: number, elapsed: number) {
  return receivedAt === null ? null : Math.max(0, serverNow - receivedAt) + Math.max(0, Math.floor(elapsed));
}

export function taxiTimeLabel(remaining: number | null, elapsed: number | null, locale: Locale = "en") {
  if (remaining === null) return "—";
  const t = copyFor(socialCopy, locale);
  if (remaining <= 0) return t("taxiTimeExpired");
  const seconds = Math.max(0, remaining - (elapsed ?? 0));
  if (!seconds) return t("taxiTimeEstimatedExpired");
  const hours = Math.floor(seconds / 3600);
  const minutes = Math.floor(seconds / 60) % 60;
  const unit = (value: number, name: "hour" | "minute" | "second") =>
    value.toLocaleString(locale, { style: "unit", unit: name, unitDisplay: "narrow" });
  const parts = [];
  if (hours) parts.push(unit(hours, "hour"));
  if (hours || minutes) parts.push(unit(minutes, "minute"));
  parts.push(unit(seconds % 60, "second"));
  return parts.join(" ");
}
