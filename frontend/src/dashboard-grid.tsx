import {
  useRef,
  useState,
  type FormEvent,
  type PointerEvent,
  type ReactNode,
} from "react";
import { Button } from "./components/ui/button";

export const titles = {
  today: "Today",
  characters: "Characters",
  live: "Live panel",
  console: "Console",
};
export type Kind = keyof typeof titles;
export type Device = "computer" | "phone";
export type Mode = "simple" | "advanced";
type Geometry = { x: number; y: number; width: number; height: number };
type Cell<K extends string> = Geometry & { kind: K; visible: boolean };
export type Board<K extends string = Kind> = { mode: Mode; blocks: Cell<K>[] };
export type Grids<K extends string = Kind> = Record<Device, Board<K>>;
export type UpdateBoard<K extends string = Kind> = (board: Board<K>, anchor?: K) => void;

export function GridControls<K extends string>({
  board,
  labels,
  saving,
  update,
}: {
  board: Board<K>;
  labels: Record<K, string>;
  saving: boolean;
  update: UpdateBoard<K>;
}) {
  const [selected, setSelected] = useState<K>(board.blocks[0].kind);
  const cell = board.blocks.find((block) => block.kind === selected) ?? board.blocks[0];
  const kind = cell.kind;
  const label = labels[kind];
  function replace(changes: Partial<Cell<K>>, anchor?: K) {
    if (saving) return;
    update(
      {
        ...board,
        blocks: board.blocks.map((block) =>
          block.kind === kind ? { ...block, ...changes } : block,
        ),
      },
      anchor,
    );
  }
  function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const form = new FormData(event.currentTarget);
    replace(
      {
        x: Number(form.get("column")) - 1,
        y: Number(form.get("row")) - 1,
        width: Number(form.get("width")),
        height: Number(form.get("height")),
      },
      kind,
    );
  }
  return (
    <div className="grid-controls">
      <label>
        Block{" "}
        <select
          value={kind}
          onChange={(event) => setSelected(event.target.value as K)}
        >
          {board.blocks.map((block) => (
            <option key={block.kind} value={block.kind}>
              {labels[block.kind]}
            </option>
          ))}
        </select>
      </label>
      <Button
        variant="outline"
        disabled={saving}
        onClick={() =>
          replace({ visible: !cell.visible }, cell.visible ? undefined : kind)
        }
      >
        {(cell.visible ? "Hide " : "Show ") + label}
      </Button>
      {cell.visible && (
        <form
          key={JSON.stringify(cell)}
          className="grid-position"
          onSubmit={submit}
        >
          <label>
            Column{" "}
            <input
              type="number"
              name="column"
              min={1}
              max={12}
              required
              defaultValue={cell.x + 1}
            />
          </label>
          <label>
            Row{" "}
            <input
              type="number"
              name="row"
              min={1}
              max={512}
              required
              defaultValue={cell.y + 1}
            />
          </label>
          <label>
            Width{" "}
            <input
              type="number"
              name="width"
              min={1}
              max={12}
              required
              defaultValue={cell.width}
            />
          </label>
          <label>
            Height{" "}
            <input
              type="number"
              name="height"
              min={1}
              max={512}
              required
              defaultValue={cell.height}
            />
          </label>
          <Button type="submit" variant="outline" disabled={saving}>
            Place {label}
          </Button>
        </form>
      )}
      <Button
        variant="outline"
        disabled={saving || !board.blocks.some((b) => b.visible)}
        onClick={() =>
          update({
            ...board,
            blocks: board.blocks.map((b) => ({ ...b, visible: false })),
          })
        }
      >
        Clear grid
      </Button>
    </div>
  );
}

type Gesture<K extends string> = {
  pointer: number;
  kind: K;
  board: Board<K>;
  resize: boolean;
  startX: number;
  startY: number;
  colStep: number;
  rowStep: number;
  initial: Geometry;
};
function targetCell(gesture: Gesture<string>, event: PointerEvent): Geometry {
  const dx = Math.round((event.clientX - gesture.startX) / gesture.colStep);
  const dy = Math.round((event.clientY - gesture.startY) / gesture.rowStep);
  const { x, y, width, height } = gesture.initial;
  return gesture.resize
    ? {
        x,
        y,
        width: Math.max(1, Math.min(12 - x, width + dx)),
        height: Math.max(1, Math.min(512 - y, height + dy)),
      }
    : {
        x: Math.max(0, Math.min(12 - width, x + dx)),
        y: Math.max(0, Math.min(512 - height, y + dy)),
        width,
        height,
      };
}
const position = ({ x, y, width, height }: Geometry) => ({
  gridArea: `${y + 1} / ${x + 1} / span ${height} / span ${width}`,
});

export function DashboardGrid<K extends string>({
  board,
  labels,
  regionLabel,
  panels,
  edit,
  saving,
  phone,
  update,
}: {
  board: Board<K>;
  labels: Record<K, string>;
  regionLabel?: string;
  panels: Partial<Record<K, ReactNode>>;
  edit: boolean;
  saving: boolean;
  phone: boolean;
  update?: UpdateBoard<K>;
}) {
  const grid = useRef<HTMLDivElement>(null);
  const drag = useRef<Gesture<K> | null>(null);
  const [preview, setPreview] = useState<Geometry | null>(null);
  function begin(
    event: PointerEvent<HTMLElement>,
    cell: Cell<K>,
    resize: boolean,
  ) {
    if (!update || saving || !grid.current || !event.isPrimary || event.button !== 0)
      return;
    const style = getComputedStyle(grid.current);
    drag.current = {
      pointer: event.pointerId,
      kind: cell.kind,
      board,
      resize,
      startX: event.clientX,
      startY: event.clientY,
      colStep: (grid.current.clientWidth + parseFloat(style.columnGap)) / 12,
      rowStep: parseFloat(style.gridAutoRows) + parseFloat(style.rowGap),
      initial: cell,
    };
    event.currentTarget.setPointerCapture(event.pointerId);
  }
  function move(event: PointerEvent) {
    if (drag.current?.pointer === event.pointerId)
      setPreview(targetCell(drag.current, event));
  }
  function cancel() {
    drag.current = null;
    setPreview(null);
  }
  function finish(event: PointerEvent) {
    const gesture = drag.current;
    if (!gesture || gesture.pointer !== event.pointerId) return;
    const geometry = targetCell(gesture, event);
    cancel();
    if (saving || gesture.board !== board) return;
    const { x, y, width, height } = gesture.initial;
    if (
      x === geometry.x &&
      y === geometry.y &&
      width === geometry.width &&
      height === geometry.height
    )
      return;
    update?.(
      {
        ...board,
        blocks: board.blocks.map((block) =>
          block.kind === gesture.kind ? { ...block, ...geometry } : block,
        ),
      },
      gesture.kind,
    );
  }
  return (
    <div
      ref={grid}
      className={
        "dashboard-grid advanced-grid" +
        (edit ? " editing" : "") +
        (phone ? " phone-preview" : "")
      }
      role="region"
      aria-label={regionLabel ?? (edit ? "Dashboard preview" : "Dashboard")}
      onPointerMove={move}
      onPointerUp={finish}
      onPointerCancel={cancel}
      onLostPointerCapture={cancel}
    >
      {board.blocks
        .filter((cell) => cell.visible)
        .map((cell) => (
          <section
            key={cell.kind}
            data-block={cell.kind}
            className="dashboard-block grid-panel"
            style={position(cell)}
            aria-label={labels[cell.kind] + " block"}
          >
            {edit && (
              <div
                className="grid-handle"
                onPointerDown={(event) => begin(event, cell, false)}
              >
                <strong>{labels[cell.kind]}</strong>
                <span>
                  {cell.width} × {cell.height}
                </span>
              </div>
            )}
            <div className="grid-content">{panels[cell.kind]}</div>
            {edit && (
              <div
                className="grid-resize"
                title={"Resize " + labels[cell.kind]}
                onPointerDown={(event) => begin(event, cell, true)}
                aria-hidden="true"
              >
                ◢
              </div>
            )}
          </section>
        ))}
      {edit && preview && (
        <div
          aria-hidden="true"
          className="grid-ghost"
          style={position(preview)}
        />
      )}
    </div>
  );
}
