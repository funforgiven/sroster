import {
  useCallback,
  useEffect,
  useRef,
  useState,
  type FormEvent,
  type PointerEvent,
  type ReactNode,
} from "react";
import { Button } from "./components/ui/button";
import { api } from "./lib/api";
import { layoutCopy, layoutEditorCopy, rosterBlockCopy } from "./lib/layout-copy";
import { sameCell, samePlacement, type Geometry } from "./lib/layout-placement";
import { useCopy, useLocale } from "./lib/locale";
import { RequestErrorText } from "./request-error-text";

export type Kind = keyof typeof rosterBlockCopy;
export type Device = "computer" | "phone";
export type Mode = "simple" | "advanced";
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
  const t = useCopy(layoutEditorCopy);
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
        {t("block")}{" "}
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
        {t(cell.visible ? "hide" : "show", { name: label })}
      </Button>
      {cell.visible && (
        <form
          key={JSON.stringify(cell)}
          className="grid-position"
          onSubmit={submit}
        >
          <label>
            {t("column")}{" "}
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
            {t("row")}{" "}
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
            {t("width")}{" "}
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
            {t("height")}{" "}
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
            {t("place", { name: label })}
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
        {t("clearGrid")}
      </Button>
    </div>
  );
}

type Gesture<K extends string> = {
  pointer: number;
  handle: HTMLElement;
  kind: K;
  board: Board<K>;
  revision: number | undefined;
  resize: boolean;
  startX: number;
  startY: number;
  colStep: number;
  rowStep: number;
  initial: Geometry;
};
type PlacementContext = { path: string; layout: string; device: Device; revision: number; csrf: string };
type Candidate<K extends string> = { gesture: Gesture<K>; geometry: Geometry; released?: boolean };
type Preview<K extends string> = { candidate: Candidate<K> } & ({ board: Board<K> } | { error: Error | "previewFailed" });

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
  placement,
}: {
  board: Board<K>;
  labels: Record<K, string>;
  regionLabel?: string;
  panels: Partial<Record<K, ReactNode>>;
  edit: boolean;
  saving: boolean;
  phone: boolean;
  update?: UpdateBoard<K>;
  placement?: PlacementContext;
}) {
  const t = useCopy(layoutEditorCopy);
  const locale = useLocale();
  const sharedText = useCopy(layoutCopy);
  const grid = useRef<HTMLDivElement>(null);
  const drag = useRef<Gesture<K> | null>(null);
  const dropped = useRef<Gesture<K> | null>(null);
  const [candidate, setCandidate] = useState<Candidate<K> | null>(null);
  const [preview, setPreview] = useState<Preview<K> | null>(null);
  const { path, layout, device, revision, csrf } = placement ?? {};
  const target = edit && !saving && candidate && candidate.gesture.board === board && candidate.gesture.revision === revision
    ? candidate : null;
  const response = target && preview && samePlacement(target, preview.candidate) ? preview : null;
  const settled = response && "board" in response ? response.board : null;
  const error = response && "error" in response ? response.error : null;
  const waitingForDrop = target?.released && !response;
  const previous = target && preview && preview.candidate.gesture === target.gesture && "board" in preview
    ? preview.board : null;

  const cancel = useCallback(() => {
    const gesture = drag.current;
    drag.current = null;
    dropped.current = null;
    if (gesture && gesture.handle.hasPointerCapture(gesture.pointer)) gesture.handle.releasePointerCapture(gesture.pointer);
    setCandidate(null);
    setPreview(null);
  }, []);

  useEffect(() => {
    const gesture = drag.current;
    if (gesture && (saving || !edit || gesture.board !== board || gesture.revision !== revision)) cancel();
  }, [board, saving, edit, revision, cancel]);

  useEffect(() => {
    if (!edit) return;
    const escape = (event: KeyboardEvent) => { if (event.key === "Escape") cancel(); };
    window.addEventListener("keydown", escape);
    window.addEventListener("blur", cancel);
    return () => {
      window.removeEventListener("keydown", escape);
      window.removeEventListener("blur", cancel);
    };
  }, [edit, cancel]);

  useEffect(() => {
    if (!target || response || !path || !layout || !device || revision === undefined || !csrf) return;
    const controller = new AbortController();
    const timer = window.setTimeout(() => {
      void api<Board<K>>(path, {
        method: "POST",
        headers: { "Content-Type": "application/json", "X-CSRF-Token": csrf },
        signal: controller.signal,
        body: JSON.stringify({ layout, device, revision, kind: target.gesture.kind, ...target.geometry }),
      }).then((placed) => {
        if (!controller.signal.aborted) setPreview({ candidate: target, board: placed });
      }).catch((failure: unknown) => {
        if (!controller.signal.aborted) setPreview({ candidate: target,
          error: failure instanceof Error ? failure : "previewFailed" });
      });
    }, 45);
    return () => {
      window.clearTimeout(timer);
      controller.abort();
    };
  }, [target, response, path, layout, device, revision, csrf]);

  useEffect(() => {
    if (!target?.released || dropped.current !== target.gesture || !response) return;
    if (!settled) {
      // Keep the failed preview visible until another gesture or dismissal.
      drag.current = null;
      dropped.current = null;
      return;
    }
    cancel();
    const { gesture, geometry } = target;
    update?.({
      ...gesture.board,
      blocks: gesture.board.blocks.map((block) => block.kind === gesture.kind ? { ...block, ...geometry } : block),
    }, gesture.kind);
  }, [target, response, settled, cancel, update]);

  function begin(
    event: PointerEvent<HTMLElement>,
    cell: Cell<K>,
    resize: boolean,
  ) {
    if (!update || !placement?.csrf || saving || drag.current || !grid.current || !event.isPrimary || event.button !== 0)
      return;
    const style = getComputedStyle(grid.current);
    const colStep = (grid.current.clientWidth + parseFloat(style.columnGap)) / 12;
    const rowStep = parseFloat(style.gridAutoRows) + parseFloat(style.rowGap);
    if (![colStep, rowStep].every((step) => Number.isFinite(step) && step > 0)) return;
    setCandidate(null);
    setPreview(null);
    drag.current = {
      pointer: event.pointerId,
      handle: event.currentTarget,
      kind: cell.kind,
      board,
      revision,
      resize,
      startX: event.clientX,
      startY: event.clientY,
      colStep,
      rowStep,
      initial: cell,
    };
    event.currentTarget.setPointerCapture(event.pointerId);
  }
  function move(event: PointerEvent) {
    const gesture = drag.current;
    if (!gesture || gesture.pointer !== event.pointerId || dropped.current === gesture) return;
    const next = { gesture, geometry: targetCell(gesture, event) };
    setCandidate((before) => {
      if (sameCell(gesture.initial, next.geometry)) return null;
      return samePlacement(next, before) ? before : next;
    });
  }
  function cancelPointer(event: PointerEvent) {
    if (drag.current?.pointer === event.pointerId && dropped.current !== drag.current) cancel();
  }
  function finish(event: PointerEvent) {
    const gesture = drag.current;
    if (!gesture || gesture.pointer !== event.pointerId || dropped.current === gesture) return;
    const geometry = targetCell(gesture, event);
    if (saving || gesture.board !== board || gesture.revision !== revision || sameCell(gesture.initial, geometry)) {
      cancel();
      return;
    }
    dropped.current = gesture;
    setCandidate({ gesture, geometry, released: true });
  }
  return (
    <><div
      ref={grid}
      className={
        "dashboard-grid advanced-grid" +
        (edit ? " editing" : "") +
        (phone ? " phone-preview" : "")
      }
      role="region"
      aria-label={regionLabel ?? t(edit ? "dashboardPreview" : "dashboard")}
      onPointerMove={move}
      onPointerUp={finish}
      onPointerCancel={cancelPointer}
      onLostPointerCapture={cancelPointer}
    >
      {(settled ?? previous ?? board).blocks
        .filter((cell) => cell.visible)
        .map((cell) => (
          <section
            key={cell.kind}
            data-block={cell.kind}
            data-placing={settled && cell.kind === target?.gesture.kind ? "true" : undefined}
            className="dashboard-block grid-panel"
            style={position(cell)}
            aria-label={t("namedBlock", { name: labels[cell.kind] })}
          >
            {edit && (
              <div
                className="grid-handle"
                onPointerDown={(event) => begin(event, cell, false)}
              >
                <strong>{labels[cell.kind]}</strong>
                <span>
                  {cell.width.toLocaleString(locale)} × {cell.height.toLocaleString(locale)}
                </span>
              </div>
            )}
            <div className="grid-content">{panels[cell.kind]}</div>
            {edit && (
              <div
                className="grid-resize"
                title={t("resize", { name: labels[cell.kind] })}
                onPointerDown={(event) => begin(event, cell, true)}
                aria-hidden="true"
              >
                ◢
              </div>
            )}
          </section>
        ))}
      {target && !settled && (
        <div
          aria-hidden="true"
          className="grid-ghost"
          data-error={error ? "true" : undefined}
          style={position(target.geometry)}
        />
      )}
    </div>
      {waitingForDrop && (
        <div className="actions">
          <span role="status">{t("checkingPlacement")}</span>
          <Button type="button" size="sm" variant="outline" onClick={cancel}>{sharedText("cancel")}</Button>
        </div>
      )}
      {error && <p className="grid-preview-error" role="status">{error === "previewFailed" ? t(error) : <RequestErrorText error={error} />}</p>}
    </>
  );
}
