export const permissionLabels = {
  run_bot: "Run the bot",
  training_area: "Training area",
  attack: "Attack",
  protection: "Protection",
  town: "Town",
  pick_filter: "Pick filter",
  conditions: "Conditions",
  notifications: "phBot notifications",
  social: "Party, union, guild and academy",
  economy_settings: "Stall, trade, masteries and quests",
  other_settings: "Other phBot settings",
  use_items: "Use items",
};

export type GrantPermission = keyof typeof permissionLabels;
export const permissionChoices = Object.keys(permissionLabels) as GrantPermission[];

export const grantPresets = {
  read: { label: "Read only", permissions: [] },
  operator: { label: "Operator", permissions: ["run_bot", "training_area"] },
  settings: { label: "Settings", permissions: permissionChoices.filter((key) => key !== "use_items") },
  play: { label: "Full gameplay", permissions: [] },
  custom: { label: "Custom", permissions: [] },
  training: { label: "Training area only", permissions: ["training_area"] },
} satisfies Record<string, { label: string; permissions: GrantPermission[] }>;

export type GrantPreset = keyof typeof grantPresets;

export function grantAccessLabel(access: "read" | "play", permissions: readonly GrantPermission[] = []) {
  if (access === "play") return grantPresets.play.label;
  for (const preset of ["read", "training", "operator", "settings"] as const) {
    const choice: { label: string; permissions: readonly GrantPermission[] } = grantPresets[preset];
    if (permissions.length === choice.permissions.length && choice.permissions.every((key) => permissions.includes(key))) {
      return choice.label;
    }
  }
  return grantPresets.custom.label;
}

export function grantPermissionSummary(permissions: readonly GrantPermission[] = []) {
  return permissionChoices.filter((key) => permissions.includes(key)).map((key) => permissionLabels[key]).join(", ");
}

export function canPerform(
  character: { access?: unknown; permissions?: readonly GrantPermission[] },
  permission: GrantPermission,
) {
  return character.access === "owner" || character.access === "play" || character.permissions?.includes(permission) === true;
}
