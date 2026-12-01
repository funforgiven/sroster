import { useRef } from "react";
import { useCopy, useLocale } from "./lib/locale";
import { rosterTableCopy } from "./lib/roster-table-copy";
import { clampColumnWidth, keyboardColumnWidth, type ColumnWidthLimits } from "./lib/roster-column-widths";

export function ColumnResize({ label, table, width, limits, revision, disabled, preview, commit }: {
  label: string;
  table: string;
  width: number;
  limits: ColumnWidthLimits;
  revision: number;
  disabled: boolean;
  preview: (width: number | null, revision: number) => void;
  commit: (width: number | null, revision: number) => void;
}) {
  const t = useCopy(rosterTableCopy);
  const locale = useLocale();
  const drag = useRef<{ pointer: number; x: number; width: number; revision: number } | null>(null);
  function stop(pointer: number) {
    const active = drag.current;
    if (active?.pointer !== pointer) return;
    drag.current = null;
    preview(null, active.revision);
  }

  return <div
    className="roster-column-resize"
    role="separator"
    tabIndex={0}
    aria-orientation="vertical"
    aria-label={t("resize", { name: label })}
    aria-controls={table}
    aria-disabled={disabled}
    aria-valuenow={width}
    aria-valuetext={t("pixels", { count: width.toLocaleString(locale) })}
    aria-valuemin={limits.min}
    aria-valuemax={limits.max}
    aria-keyshortcuts="ArrowLeft ArrowRight Home End Enter"
    title={t("resizeHelp")}
    onPointerDown={(event) => {
      if (disabled || event.button !== 0 || !event.isPrimary || drag.current) return;
      event.currentTarget.focus({ preventScroll: true });
      event.currentTarget.setPointerCapture(event.pointerId);
      drag.current = { pointer: event.pointerId, x: event.clientX, width, revision };
    }}
    onPointerMove={(event) => {
      const active = drag.current;
      if (disabled || active?.pointer !== event.pointerId) return;
      const delta = event.clientX - active.x;
      preview(Math.abs(delta) < 3 ? null : clampColumnWidth(active.width + delta, limits), active.revision);
    }}
    onPointerUp={(event) => {
      const active = drag.current;
      if (active?.pointer !== event.pointerId) return;
      drag.current = null;
      const delta = event.clientX - active.x;
      if (disabled || Math.abs(delta) < 3) preview(null, active.revision);
      else commit(clampColumnWidth(active.width + delta, limits), active.revision);
    }}
    onPointerCancel={(event) => stop(event.pointerId)}
    onLostPointerCapture={(event) => stop(event.pointerId)}
    onDoubleClick={() => { if (!disabled && !drag.current) commit(null, revision); }}
    onKeyDown={(event) => {
      const active = drag.current;
      if (event.key === "Escape" && active) {
        event.preventDefault();
        stop(active.pointer);
        if (event.currentTarget.hasPointerCapture(active.pointer)) {
          event.currentTarget.releasePointerCapture(active.pointer);
        }
        return;
      }
      if (active || disabled) return;
      const next = keyboardColumnWidth(event.key, width, limits);
      if (next === undefined) return;
      event.preventDefault();
      commit(next, revision);
    }}
  />;
}
