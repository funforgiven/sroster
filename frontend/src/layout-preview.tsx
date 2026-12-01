import { titles as rosterTitles } from "./dashboard-grid";
import type { LayoutShape } from "./lib/layout-gallery";
import { titles as overviewTitles } from "./lib/overview-layouts";

export function LayoutPreview({ layout, label = "Layout preview" }: { layout: LayoutShape; label?: string }) {
  const grid = layout.surface === "roster"
    ? { ...layout.board.grid, blocks: layout.board.grid.blocks.map((block) => ({ ...block, title: rosterTitles[block.kind] })) }
    : layout.board.grid && { ...layout.board.grid, blocks: layout.board.grid.blocks.map((block) => ({ ...block, title: overviewTitles[block.kind] })) };
  if (grid?.mode === "advanced") {
    const cells = grid.blocks.filter((block) => block.visible);
    if (cells.length === 0) return <p className="layout-preview">All blocks hidden</p>;
    const rows = Math.max(...cells.map((block) => block.y + block.height));
    return <div className="layout-preview advanced" role="group" aria-label={label}
      style={{ gridTemplateRows: `repeat(${rows}, minmax(0, 1fr))` }}>
      {cells.map((block) => <span key={block.kind} title={block.title} style={{
        gridColumn: `${block.x + 1} / span ${block.width}`,
        gridRow: `${block.y + 1} / span ${block.height}`,
      }}>{block.title}</span>)}
    </div>;
  }
  const blocks = (layout.surface === "roster"
    ? layout.board.blocks.map((block) => ({ ...block, title: rosterTitles[block.kind] }))
    : layout.board.blocks.map((block) => ({ ...block, title: overviewTitles[block.kind] })))
    .filter((block) => block.visible);
  return <div className="layout-preview" role="group" aria-label={label}>
    {blocks.length ? blocks.map((block) => <span key={block.kind} style={{ gridColumn: `span ${block.width}` }}>
      {block.title}
    </span>) : <p>All blocks hidden</p>}
  </div>;
}
