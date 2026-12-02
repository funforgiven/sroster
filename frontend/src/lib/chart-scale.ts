import type { Locale } from "./locale";
import { formatPing } from "./statistics-format.ts";

export type AxisFormatKind = "number" | "percent" | "ms" | "signed";

export type ScaleOptions = {
  zeroFloor?: boolean;
  integer?: boolean;
  includeZero?: boolean;
  tickCount?: number;
};

export type AxisScale = {
  min: number;
  max: number;
  ticks: number[];
};

function niceStep(rough: number, integer: boolean) {
  if (!Number.isFinite(rough) || rough <= 0) return 1;
  const exponent = Math.floor(Math.log10(rough));
  const power = 10 ** exponent;
  const fraction = rough / power;
  const factor = fraction <= 1 ? 1 : fraction <= 2 ? 2 : fraction <= 2.5 ? 2.5 : fraction <= 5 ? 5 : 10;
  const step = factor * power;
  return integer ? Math.max(1, Math.ceil(step)) : step;
}

function cleanFloat(value: number) {
  if (Math.abs(value) < 1e-12) return 0;
  return Number(value.toPrecision(10));
}

export function niceScale(values: readonly number[], options: ScaleOptions = {}): AxisScale {
  const finite = values.filter((v) => Number.isFinite(v));
  const targetTicks = Math.max(2, options.tickCount ?? 5);
  const integer = options.integer === true;

  if (!finite.length) {
    return { min: 0, max: 4, ticks: [0, 1, 2, 3, 4] };
  }

  let dataMin = Math.min(...finite);
  let dataMax = Math.max(...finite);

  if (options.zeroFloor && dataMin >= 0) dataMin = 0;
  if (options.includeZero) {
    dataMin = Math.min(dataMin, 0);
    dataMax = Math.max(dataMax, 0);
  }

  if (dataMin === dataMax) {
    if (dataMin === 0) {
      const top = integer ? 4 : 4;
      return { min: 0, max: top, ticks: [0, 1, 2, 3, 4] };
    }
    if (integer) {
      const lo = Math.max(0, Math.floor(dataMin) - 1);
      const hi = Math.ceil(dataMax) + 1;
      const ticks: number[] = [];
      for (let v = lo; v <= hi; v += 1) ticks.push(v);
      return { min: lo, max: hi, ticks };
    }
    const pad = Math.max(Math.abs(dataMin) * 0.08, 1e-3);
    dataMin = options.zeroFloor && dataMin > 0 ? 0 : dataMin - pad;
    dataMax = dataMax + pad;
  }

  const rawStep = (dataMax - dataMin) / (targetTicks - 1);
  const step = niceStep(rawStep, integer);
  let min = cleanFloat(Math.floor(dataMin / step) * step);
  let max = cleanFloat(Math.ceil(dataMax / step) * step);

  if (options.zeroFloor && min < 0 && Math.min(...finite) >= 0) min = 0;
  if (max <= min) max = cleanFloat(min + step);

  const ticks: number[] = [];
  const count = Math.min(12, Math.round((max - min) / step));
  for (let i = 0; i <= count; i += 1) {
    ticks.push(cleanFloat(min + i * step));
  }
  if (options.includeZero && min < 0 && max > 0 && !ticks.includes(0)) {
    ticks.push(0);
    ticks.sort((a, b) => a - b);
  }

  return { min, max, ticks };
}

export function formatCompactAxis(value: number, locale: Locale, kind: AxisFormatKind, compactDigits = 1): string {
  if (!Number.isFinite(value)) return "—";
  if (kind === "ms") return formatPing(value, locale);
  if (kind === "percent") {
    const abs = Math.abs(value);
    const digits = abs >= 100 ? 0 : abs >= 10 ? 1 : 2;
    return new Intl.NumberFormat(locale, {
      style: "percent",
      maximumFractionDigits: digits,
    }).format(value / 100);
  }
  const abs = Math.abs(value);
  const signDisplay = kind === "signed" ? "exceptZero" : "auto";
  if (abs >= 10_000) {
    return new Intl.NumberFormat(locale, {
      notation: "compact",
      maximumFractionDigits: compactDigits,
      signDisplay,
    }).format(value);
  }
  return new Intl.NumberFormat(locale, {
    maximumFractionDigits: Number.isInteger(value) ? 0 : 2,
    signDisplay,
  }).format(value);
}

export function formatAxisTicks(ticks: readonly number[], locale: Locale, kind: AxisFormatKind): string[] {
  for (let digits = 1; digits <= 3; digits++) {
    const labels = ticks.map((tick) => formatCompactAxis(tick, locale, kind, digits));
    const uniqueValues = new Set(ticks).size;
    if (uniqueValues <= 1 || new Set(labels).size === uniqueValues) return labels;
  }
  return ticks.map((tick) => formatCompactAxis(tick, locale, kind, 3));
}

export type PlacedTick = { index: number; x: number; label: string; anchor: "start" | "middle" | "end" };

export function placeAxisTicks(
  indices: readonly number[],
  xFor: (index: number) => number,
  labelFor: (index: number) => string,
  minGap = 12,
  charWidth = 6.6,
): PlacedTick[] {
  if (indices.length === 0) return [];
  const lastIdx = indices.length - 1;
  const span = (x: number, label: string, anchor: "start" | "middle" | "end") => {
    const w = Math.max(24, label.length * charWidth);
    if (anchor === "start") return [x, x + w] as const;
    if (anchor === "end") return [x - w, x] as const;
    return [x - w / 2, x + w / 2] as const;
  };
  const kept: Array<PlacedTick & { left: number; right: number }> = [];
  for (let pos = 0; pos < indices.length; pos++) {
    const index = indices[pos];
    const anchor: "start" | "middle" | "end" = pos === 0 ? "start" : pos === lastIdx ? "end" : "middle";
    const x = xFor(index);
    const label = labelFor(index);
    const [left, right] = span(x, label, anchor);
    if (pos === 0) {
      kept.push({ index, x, label, anchor, left, right });
      continue;
    }
    if (pos === lastIdx) {
      while (kept.length > 1 && kept[kept.length - 1].right + minGap > left) kept.pop();
      if (kept[kept.length - 1].right + minGap <= left) {
        kept.push({ index, x, label, anchor, left, right });
      }
      continue;
    }
    if (left >= kept[kept.length - 1].right + minGap) {
      kept.push({ index, x, label, anchor, left, right });
    }
  }
  return kept.map(({ index, x, label, anchor }) => ({ index, x, label, anchor }));
}

export function pickTickIndices(count: number, maxTicks: number): number[] {
  if (count <= 0) return [];
  const limit = Math.max(2, Math.floor(maxTicks));
  if (count <= limit) return Array.from({ length: count }, (_, i) => i);
  const indices: number[] = [];
  for (let i = 0; i < limit; i += 1) {
    const index = Math.round((i * (count - 1)) / (limit - 1));
    if (indices.at(-1) !== index) indices.push(index);
  }
  return indices;
}

export function timeWindowTicks(start: number, end: number, maxTicks: number): number[] {
  if (start >= end) return [start];
  const step = niceStep((end - start) / Math.max(1, maxTicks - 1), false);
  const ticks = [start];
  for (let at = Math.floor(start / step) * step + step; at < end; at += step) {
    const tick = cleanFloat(at);
    if (tick > start && tick < end) ticks.push(tick);
  }
  ticks.push(end);
  return ticks;
}

export function timeWindowFraction(at: number, start: number, end: number): number {
  return start < end ? (at - start) / (end - start) : 0.5;
}

export function nearestTimeIndex(items: readonly { at: number }[], at: number): number {
  let nearest = 0;
  for (let index = 1; index < items.length; index += 1) {
    if (Math.abs(items[index].at - at) <= Math.abs(items[nearest].at - at)) nearest = index;
  }
  return nearest;
}

export function formatTimeTick(
  atSeconds: number,
  spanSeconds: number,
  locale: Locale,
  timeZone?: string,
): string {
  const date = new Date(atSeconds * 1000);
  if (spanSeconds > 36 * 3600) {
    return date.toLocaleDateString(locale, { month: "short", day: "numeric", timeZone });
  }
  return date.toLocaleTimeString(locale, { hour: "2-digit", minute: "2-digit", timeZone });
}

export type PlotPoint = { x: number; y: number };

export type LineGeometry = {
  lines: string[];
  areas: string[];
  isolated: PlotPoint[];
};

export function buildLineSegments(
  points: readonly { x: number; y: number | null; breakBefore?: boolean }[],
  baselineY: number,
): LineGeometry {
  const lines: string[] = [];
  const areas: string[] = [];
  const isolated: PlotPoint[] = [];
  let run: PlotPoint[] = [];

  const flush = () => {
    if (run.length === 1) {
      isolated.push(run[0]);
    } else if (run.length >= 2) {
      const line = run
        .map((p, i) => `${i === 0 ? "M" : "L"}${p.x.toFixed(1)},${p.y.toFixed(1)}`)
        .join(" ");
      lines.push(line);
      const first = run[0];
      const last = run[run.length - 1];
      areas.push(
        `${line} L${last.x.toFixed(1)},${baselineY.toFixed(1)} L${first.x.toFixed(1)},${baselineY.toFixed(1)} Z`,
      );
    }
    run = [];
  };

  for (const point of points) {
    if (point.breakBefore) flush();
    if (point.y == null || !Number.isFinite(point.y)) {
      flush();
    } else {
      run.push({ x: point.x, y: point.y });
    }
  }
  flush();

  return { lines, areas, isolated };
}

export function nearestBucketIndex(
  pointerX: number,
  plotLeft: number,
  plotWidth: number,
  count: number,
): number {
  if (count <= 1 || plotWidth <= 0) return 0;
  const ratio = Math.max(0, Math.min(1, (pointerX - plotLeft) / plotWidth));
  return Math.round(ratio * (count - 1));
}
