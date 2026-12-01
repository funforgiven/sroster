export const defaultMapIdleMinutes = 15;

export function remainingMapActivity(lastActive: number, now: number, minutes: number): number {
  const elapsed = Math.max(0, now - lastActive);
  return Math.max(0, minutes * 60_000 - elapsed);
}
