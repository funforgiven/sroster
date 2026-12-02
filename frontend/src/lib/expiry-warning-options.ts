import { latestPreferenceRevision } from "./preference-revision.ts";

export type ExpiryStyle = "color" | "pulsing";
export type ExpirySettings = { revision: number; days: number; style: ExpiryStyle };
export type ExpiryOptions = { settings: ExpirySettings; days: number[]; styles: ExpiryStyle[] };

export function latestExpiryWarningOptions(current: ExpiryOptions | undefined, incoming: ExpiryOptions): ExpiryOptions {
  if (current && latestPreferenceRevision(current.settings, incoming.settings) === current.settings) return current;
  return incoming;
}
