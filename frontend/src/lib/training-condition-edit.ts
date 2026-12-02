import type { SavedTrainingCondition, TrainingConditionType } from "../profile-settings";

type LevelRule = Extract<SavedTrainingCondition, { kind: "level" }>;
export type ConditionIntent =
  | { operation: "add" | "clear" }
  | { operation: "replace" | "remove"; index: number; previous: LevelRule };
export type ConditionChange =
  | { operation: "add"; area: string; level: number }
  | { operation: "replace"; index: number; area: string; level: number }
  | { operation: "remove"; index: number }
  | { operation: "clear" };

export const trainingConditionLimit = 128;

export function trainingConditionChange(
  intent: ConditionIntent,
  target: { area: string; level: string },
  rules: SavedTrainingCondition[],
  areas: { name: string }[],
  type: TrainingConditionType,
): ConditionChange | null {
  if (intent.operation === "clear") {
    return rules.length > 0 && rules.every((rule) => rule.kind === "level") ? { operation: "clear" } : null;
  }
  if ("previous" in intent) {
    const current = rules[intent.index];
    if (current?.kind !== "level" || current.area !== intent.previous.area || current.level !== intent.previous.level) return null;
    if (intent.operation === "remove") return { operation: "remove", index: intent.index };
  }
  const { area } = target;
  const level = Number(target.level);
  if (!/^[0-9]{1,3}$/.test(target.level) || level < type.min || level > type.max
      || !areas.some((row) => row.name === area)
      || rules.some((rule) => rule.kind === "level" && rule.area === area && rule.level === level)) return null;
  if ("index" in intent) return { operation: "replace", index: intent.index, area, level };
  return rules.length < trainingConditionLimit ? { operation: "add", area, level } : null;
}
