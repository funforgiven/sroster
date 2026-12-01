import type { TerrainSurface3d } from "./types";

const MAX_EDGE = 1536;
const MAX_BYTES = 768 * 1024;

export function terrainSurfaceUrl(surface: TerrainSurface3d): string | null {
  const { edge, jpeg } = surface;
  if (!Number.isInteger(edge) || edge < 1 || edge > MAX_EDGE || typeof jpeg !== "string"
    || jpeg.length > 4 * Math.ceil(MAX_BYTES / 3)) return null;
  let bytes: string;
  try {
    bytes = atob(jpeg);
  } catch {
    return null;
  }
  if (bytes.length > MAX_BYTES || !bytes.startsWith("\xff\xd8")) return null;

  const word = (offset: number) => (bytes.charCodeAt(offset) << 8) | bytes.charCodeAt(offset + 1);
  let offset = 2;
  while (offset + 4 <= bytes.length && bytes.charCodeAt(offset) === 0xff) {
    while (bytes.charCodeAt(offset) === 0xff) offset++;
    const marker = bytes.charCodeAt(offset++);
    if (marker === 0xda || marker === 0xd9 || offset + 2 > bytes.length) return null;
    const length = word(offset);
    if (length < 2 || offset + length > bytes.length) return null;
    // Check dimensions at the JPEG frame header before invoking the browser decoder.
    if (marker === 0xc0 || marker === 0xc2) {
      return length >= 8 && word(offset + 3) === edge && word(offset + 5) === edge
        ? `data:image/jpeg;base64,${jpeg}` : null;
    }
    offset += length;
  }
  return null;
}
