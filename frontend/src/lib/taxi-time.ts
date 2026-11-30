export function taxiObservationAge(receivedAt: number | null, serverNow: number, elapsed: number) {
  return receivedAt === null ? null : Math.max(0, serverNow - receivedAt) + Math.max(0, Math.floor(elapsed));
}

export function taxiTimeLabel(remaining: number | null, elapsed: number | null) {
  if (remaining === null) return "—";
  if (remaining <= 0) return "Elapsed at observation";
  const seconds = Math.max(0, remaining - (elapsed ?? 0));
  if (!seconds) return "Time elapsed (estimate)";
  const hours = Math.floor(seconds / 3600);
  const minutes = Math.floor(seconds / 60) % 60;
  return [hours ? `${hours}h` : "", hours || minutes ? `${minutes}m` : "", `${seconds % 60}s`]
    .filter(Boolean).join(" ");
}
