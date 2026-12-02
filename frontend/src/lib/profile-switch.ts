export function profileSwitchChoices(active: string, advertised: unknown) {
  if (!Array.isArray(advertised) || !advertised.includes(active)) return null;
  return [...new Set(advertised.filter((name): name is string => typeof name === "string"))];
}
