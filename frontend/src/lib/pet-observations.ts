export type PetKind = "attack" | "wolf" | "transport" | "horse" | "pick" | "fellow" | "unknown";

type PetRow = { kind: PetKind };

export function observedPetPresence(
  reported: boolean | null | undefined,
  pets: readonly PetRow[] | null | undefined,
  kinds: readonly PetKind[],
): boolean | null {
  if (reported !== undefined) return reported;
  if (pets == null) return null;
  if (pets.some((pet) => kinds.includes(pet.kind))) return true;
  return pets.some((pet) => pet.kind === "unknown") ? null : false;
}

export function identifiablePetCargo(pets: readonly PetRow[] | null | undefined, kind: "pick" | "transport") {
  return pets != null && pets.every((pet) => pet.kind !== "unknown")
    && pets.filter((pet) => pet.kind === kind).length === 1;
}
