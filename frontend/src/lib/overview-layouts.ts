import type { FlowBlock } from "../flow-cards-editor";

export const titles = {
  now: "Now", map: "Live map", pace: "Pace", drops: "Last drops", deaths: "Last deaths",
  controls: "Controls", supplies: "Supplies", training: "Training area", party: "Party",
  stall: "Stall", pets: "Pet and transport", details: "Details", console: "Console",
};
export type Card = keyof typeof titles;
export type Device = "computer" | "phone";
export type Devices = Record<Device, FlowBlock<Card>[]>;
export type Layout = { id: string; name: string; devices: Devices };
export type Override = { character_id: number; device: Device; layout: string | null };
export type Settings = {
  revision: number;
  layouts: Layout[];
  defaults: Record<Device, string | null>;
  overrides: Override[];
};

export const deviceNames: Record<Device, string> = { computer: "Computer", phone: "Phone" };
export const devices: Device[] = ["computer", "phone"];

export function overrideFor(settings: Settings, id: number, device: Device) {
  return settings.overrides.find((pick) => pick.character_id === id && pick.device === device);
}

export function activeLayout(settings: Settings, id: number, device: Device) {
  const override = overrideFor(settings, id, device);
  return override ? override.layout : settings.defaults[device];
}

export function setOverride(settings: Settings, id: number, device: Device, layout: string | null | undefined) {
  const overrides = settings.overrides.filter((pick) => pick.character_id !== id || pick.device !== device);
  if (layout !== undefined) overrides.push({ character_id: id, device, layout });
  return { ...settings, overrides };
}

export function deleteLayout(settings: Settings, id: string): Settings {
  return {
    ...settings,
    layouts: settings.layouts.filter((layout) => layout.id !== id),
    defaults: {
      computer: settings.defaults.computer === id ? null : settings.defaults.computer,
      phone: settings.defaults.phone === id ? null : settings.defaults.phone,
    },
    overrides: settings.overrides.filter((pick) => pick.layout !== id),
  };
}
