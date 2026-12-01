import { useCallback, useEffect, useRef, useState, type PointerEvent, type ReactNode } from "react";
import { GripVertical } from "lucide-react";
import { Button } from "./components/ui/button";
import { layoutEditorCopy } from "./lib/layout-copy";
import { useCopy, useLocale } from "./lib/locale";
import { reorderLayoutRows } from "./lib/layout-reordering";

export type FlowBlock<Kind extends string> = { kind: Kind; width: 1 | 2; visible: boolean };

type Point = { x: number; y: number };
type Drag<Kind extends string> = {
  pointer: number;
  source: Kind;
  handle: HTMLSpanElement;
  blocks: FlowBlock<Kind>[];
  start: Point;
  point: Point;
  moved: boolean;
  frame: number | null;
};

function pointOf(event: PointerEvent): Point {
  return { x: event.clientX, y: event.clientY };
}

function rowAt(list: HTMLOListElement, { x, y }: Point): string | null {
  const row = list.ownerDocument.elementFromPoint(x, y)?.closest<HTMLElement>("[data-layout-row]");
  return row?.parentElement === list ? row.dataset.layoutRow ?? null : null;
}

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
  const t = useCopy(layoutEditorCopy);
  const locale = useLocale();
  const list = useRef<HTMLOListElement>(null);
  const drag = useRef<Drag<Kind> | null>(null);
  const [drop, setDrop] = useState<{ source: Kind; target: string | null } | null>(null);
  const cancel = useCallback(() => {
    const active = drag.current;
    if (!active) return;
    drag.current = null;
    if (active.frame !== null) window.cancelAnimationFrame(active.frame);
    if (active.handle.hasPointerCapture(active.pointer)) active.handle.releasePointerCapture(active.pointer);
    setDrop(null);
  }, []);

  useEffect(() => {
    if (saving || drag.current?.blocks !== blocks) cancel();
  }, [blocks, saving, cancel]);

  useEffect(() => {
    function escape(event: KeyboardEvent) {
      if (event.key === "Escape") cancel();
    }
    window.addEventListener("keydown", escape);
    window.addEventListener("blur", cancel);
    return () => {
      const active = drag.current;
      if (active?.frame != null) window.cancelAnimationFrame(active.frame);
      window.removeEventListener("keydown", escape);
      window.removeEventListener("blur", cancel);
    };
  }, [cancel]);

  function move(from: Kind, to: Kind) {
    if (saving) return;
    const next = reorderLayoutRows(blocks, from, to);
    if (next) update(next);
  }

  function begin(event: PointerEvent<HTMLSpanElement>, source: Kind) {
    if (saving || drag.current || !event.isPrimary || event.button !== 0) return;
    const start = pointOf(event);
    const handle = event.currentTarget;
    handle.setPointerCapture(event.pointerId);
    drag.current = { pointer: event.pointerId, source, handle, blocks, start, point: start, moved: false, frame: null };
  }

  function preview(active: Drag<Kind>) {
    const target = list.current ? rowAt(list.current, active.point) : null;
    setDrop((previous) => previous && previous.source === active.source && previous.target === target
      ? previous : { source: active.source, target });
  }

  function scrollAtEdge(active: Drag<Kind>) {
    if (active.frame !== null || !list.current) return;
    active.frame = window.requestAnimationFrame(() => {
      active.frame = null;
      if (drag.current !== active || !list.current) return;
      const bounds = list.current.getBoundingClientRect();
      const { x, y } = active.point;
      const viewport = window.innerHeight;
      if (x < bounds.left || x > bounds.right || y < 0 || y > viewport) return;
      const edge = Math.min(80, viewport / 4);
      const delta = y < edge && bounds.top < edge ? -Math.ceil((edge - y) / 5)
        : y > viewport - edge && bounds.bottom > viewport - edge ? Math.ceil((y - viewport + edge) / 5) : 0;
      if (!delta) return;
      const before = window.scrollY;
      window.scrollBy(0, delta);
      preview(active);
      if (window.scrollY !== before) scrollAtEdge(active);
    });
  }

  function track(event: PointerEvent<HTMLOListElement>) {
    const active = drag.current;
    if (!active || active.pointer !== event.pointerId) return;
    const point = pointOf(event);
    if (!active.moved && Math.hypot(point.x - active.start.x, point.y - active.start.y) < 4) return;
    active.moved = true;
    active.point = point;
    preview(active);
    scrollAtEdge(active);
  }

  function end(event: PointerEvent<HTMLOListElement>) {
    const active = drag.current;
    if (!active || active.pointer !== event.pointerId) return;
    const target = active.moved ? rowAt(event.currentTarget, pointOf(event)) : null;
    cancel();
    const row = blocks.find(({ kind }) => kind === target);
    if (row && active.blocks === blocks) move(active.source, row.kind);
  }

  function cancelPointer(event: PointerEvent<HTMLOListElement>) {
    if (drag.current?.pointer === event.pointerId) cancel();
  }

  function change(kind: Kind, patch: Partial<FlowBlock<Kind>>) {
    update(blocks.map((b) => (b.kind === kind ? { ...b, ...patch } : b)));
  }
  const sourceIndex = drop ? blocks.findIndex(({ kind }) => kind === drop.source) : -1;
  return (
    <ol ref={list} className="layout-blocks" aria-label={label} onPointerMove={track} onPointerUp={end}
      onPointerCancel={cancelPointer} onLostPointerCapture={cancelPointer}>
      {blocks.map((b, i) => (
        <li
          key={b.kind}
          data-layout-row={b.kind}
          data-layout-drop={drop?.target === b.kind && i !== sourceIndex ? (i < sourceIndex ? "before" : "after") : undefined}
        >
          <div className="layout-row-title">
            <span className="layout-drag-handle" title={saving ? undefined : t("drag", { name: titles[b.kind] })}
              aria-hidden="true" data-enabled={!saving || undefined} data-dragging={drop?.source === b.kind || undefined}
              onPointerDown={(event) => begin(event, b.kind)}>
              <GripVertical size={18} />
            </span>
            <strong>{titles[b.kind]}</strong>
          </div>
          <div className="actions">
            <Button
              variant="outline"
              disabled={saving || i === 0}
              aria-label={t("up", { name: titles[b.kind] })}
              onClick={() => move(b.kind, blocks[i - 1].kind)}
            >
              ↑
            </Button>
            <Button
              variant="outline"
              disabled={saving || i === blocks.length - 1}
              aria-label={t("down", { name: titles[b.kind] })}
              onClick={() => move(b.kind, blocks[i + 1].kind)}
            >
              ↓
            </Button>
            <Button
              variant="outline"
              disabled={saving}
              aria-label={
                t("span", { name: titles[b.kind], count: b.width.toLocaleString(locale), total: (2).toLocaleString(locale) })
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
              {t(b.visible ? "hide" : "show", { name: titles[b.kind] })}
            </Button>}
          </div>
        </li>
      ))}
    </ol>
  );
}
