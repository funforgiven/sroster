export function applyLiveVisibility<Block extends { kind: string; visible: boolean }>(blocks: Block[], hide: boolean) {
  return hide ? blocks.map((block) => block.kind === "live" ? { ...block, visible: false } : block) : blocks;
}
