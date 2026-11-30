import { useState, type ReactNode } from "react";
import { Button } from "./components/ui/button";

export type FlowBlock<Kind extends string> = { kind: Kind; width: 1 | 2; visible: boolean };

export function FlowCardsEditor<Kind extends string>({
  blocks,
  titles,
  label,
  update,
  saving,
  visibilityControl,
}: {
  blocks: FlowBlock<Kind>[];
  titles: Record<Kind, string>;
  label: string;
  update: (blocks: FlowBlock<Kind>[]) => void;
  saving: boolean;
  visibilityControl?: (block: FlowBlock<Kind>) => ReactNode;
}) {
  const [drag, setDrag] = useState<Kind | null>(null);
  function move(from: Kind, to: Kind) {
    if (saving || from === to) return;
    const next = [...blocks];
    const index = next.findIndex((b) => b.kind === from);
    const target = next.findIndex((b) => b.kind === to);
    if (index < 0 || target < 0) return;
    const [block] = next.splice(index, 1);
    next.splice(target, 0, block);
    update(next);
  }
  function change(kind: Kind, patch: Partial<FlowBlock<Kind>>) {
    update(blocks.map((b) => (b.kind === kind ? { ...b, ...patch } : b)));
  }
  return (
    <ol className="layout-blocks" aria-label={label}>
      {blocks.map((b, i) => (
        <li
          key={b.kind}
          draggable={!saving}
          onDragStart={(e) => {
            setDrag(b.kind);
            e.dataTransfer.setData("text/plain", b.kind);
            e.dataTransfer.effectAllowed = "move";
          }}
          onDragEnd={() => setDrag(null)}
          onDragOver={(e) => {
            if (drag) e.preventDefault();
          }}
          onDrop={(e) => {
            e.preventDefault();
            if (drag) move(drag, b.kind);
            setDrag(null);
          }}
        >
          <strong>{titles[b.kind]}</strong>
          <div className="actions">
            <Button
              variant="outline"
              disabled={saving || i === 0}
              aria-label={"Move " + titles[b.kind] + " up"}
              onClick={() => move(b.kind, blocks[i - 1].kind)}
            >
              ↑
            </Button>
            <Button
              variant="outline"
              disabled={saving || i === blocks.length - 1}
              aria-label={"Move " + titles[b.kind] + " down"}
              onClick={() => move(b.kind, blocks[i + 1].kind)}
            >
              ↓
            </Button>
            <Button
              variant="outline"
              disabled={saving}
              aria-label={
                titles[b.kind] + ": " + b.width + " of 2 columns wide"
              }
              onClick={() => change(b.kind, { width: b.width === 2 ? 1 : 2 })}
            >
              {b.width}/2
            </Button>
            {visibilityControl?.(b) ?? <Button
              variant="outline"
              disabled={saving}
              onClick={() => change(b.kind, { visible: !b.visible })}
            >
              {(b.visible ? "Hide " : "Show ") + titles[b.kind]}
            </Button>}
          </div>
        </li>
      ))}
    </ol>
  );
}
