export type Geometry = { x: number; y: number; width: number; height: number };
type Placement<Gesture> = { gesture: Gesture; geometry: Geometry };

export function sameCell(a: Geometry, b: Geometry) {
  return a.x === b.x && a.y === b.y && a.width === b.width && a.height === b.height;
}

export function samePlacement<Gesture>(candidate: Placement<Gesture>, preview: Placement<Gesture> | null | undefined) {
  return preview != null && preview.gesture === candidate.gesture && sameCell(preview.geometry, candidate.geometry);
}
