import { useEffect, useId, useRef, useState, type KeyboardEvent, type PointerEvent, type ReactNode } from "react";
import {
  buildLineSegments,
  formatCompactAxis,
  formatTimeTick,
  nearestBucketIndex,
  nearestTimeIndex,
  niceScale,
  pickTickIndices,
  timeWindowFraction,
  timeWindowTicks,
  type AxisFormatKind,
  type ScaleOptions,
} from "../lib/chart-scale";
import type { Locale } from "../lib/locale";

function useContainerWidth(initial = 520) {
  const ref = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(initial);

  useEffect(() => {
    const node = ref.current;
    if (!node) return;
    const measure = (next: number) => {
      const rounded = Math.round(next);
      if (rounded > 0) setWidth(rounded);
    };
    measure(node.getBoundingClientRect().width);
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver((entries) => {
      for (const entry of entries) measure(entry.contentRect.width);
    });
    observer.observe(node);
    return () => observer.disconnect();
  }, []);

  return { ref, width };
}

function axisGutter(labels: string[]) {
  const longest = labels.reduce((best, text) => Math.max(best, text.length), 0);
  return Math.max(40, Math.min(78, Math.ceil(longest * 6.8 + 14)));
}

function tooltipStyle(anchorX: number, containerWidth: number) {
  const flip = anchorX > containerWidth * 0.56;
  return flip
    ? { right: `${Math.max(8, containerWidth - anchorX + 12)}px` }
    : { left: `${Math.max(8, anchorX + 12)}px` };
}

export type ChartSeries<T> = {
  key: string;
  label: string;
  color: string;
  value: (item: T) => number | null | undefined;
  format: (value: number | null | undefined) => string;
  dashed?: boolean;
  area?: boolean;
  optional?: boolean;
  inTooltip?: boolean;
};

export function TimeSeriesChart<T extends { at: number }>({
  title,
  subtitle,
  items,
  series,
  locale,
  axisKind = "number",
  scaleOptions,
  summary,
  emptyMessage,
  ariaLabel,
  height = 192,
  toggleable = false,
  tooltipNote,
  formatTime,
  timeWindow,
}: {
  title: string;
  subtitle?: string;
  items: readonly T[];
  series: readonly ChartSeries<T>[];
  locale: Locale;
  axisKind?: AxisFormatKind;
  scaleOptions?: ScaleOptions;
  summary?: string;
  emptyMessage: string;
  ariaLabel: string;
  height?: number;
  toggleable?: boolean;
  tooltipNote?: (item: T) => string | null;
  formatTime?: (at: number) => string;
  timeWindow?: { start: number; end: number; maxSampleGap: number; formatTick: (at: number) => string };
}) {
  const uid = useId().replace(/:/g, "");
  const { ref, width } = useContainerWidth(520);
  const [hidden, setHidden] = useState<string[]>([]);
  const [active, setActive] = useState<number | null>(null);

  const visibleSeries = series.filter((s) => !hidden.includes(s.key));
  const plottedSeries = visibleSeries.length ? visibleSeries : series.slice(0, 1);

  const allValues = plottedSeries.flatMap((s) =>
    items.flatMap((item) => {
      const value = s.value(item);
      return typeof value === "number" && Number.isFinite(value) ? [value] : [];
    }),
  );
  const hasAnyData = series.some((s) =>
    items.some((item) => {
      const value = s.value(item);
      return typeof value === "number" && Number.isFinite(value);
    }),
  );

  function toggleSeries(key: string) {
    setHidden((current) => {
      if (current.includes(key)) return current.filter((item) => item !== key);
      const remaining = series.filter((s) => !s.optional && s.key !== key && !current.includes(s.key));
      if (!remaining.length) return current;
      return [...current, key];
    });
  }

  const header = (
    <div className="chart-card-head">
      <div className="chart-card-title">
        <figcaption>{title}</figcaption>
        {subtitle && <small>{subtitle}</small>}
      </div>
      {toggleable && series.length > 1 ? (
        <div className="chart-legend" role="group" aria-label={title}>
          {series.map((s) => {
            const isOff = hidden.includes(s.key);
            return (
              <button
                key={s.key}
                type="button"
                className="chart-legend-pill"
                aria-pressed={!isOff}
                data-inactive={isOff || undefined}
                onClick={() => toggleSeries(s.key)}
              >
                <span className="chart-swatch" style={{ background: s.color }} aria-hidden="true" />
                <span>{s.label}</span>
              </button>
            );
          })}
        </div>
      ) : summary ? (
        <small className="chart-summary">{summary}</small>
      ) : null}
    </div>
  );

  if (!hasAnyData || !items.length) {
    return (
      <figure className="statistics-chart">
        {header}
        <div className="chart-empty">
          <p>{emptyMessage}</p>
        </div>
      </figure>
    );
  }

  const scale = niceScale(allValues, { tickCount: 5, ...scaleOptions });
  const tickLabels = scale.ticks.map((tick) => formatCompactAxis(tick, locale, axisKind));
  const padLeft = axisGutter(tickLabels);
  const padRight = 12;
  const padTop = 10;
  const padBottom = 26;
  const plotW = Math.max(80, width - padLeft - padRight);
  const plotH = Math.max(60, height - padTop - padBottom);
  const baselineY = padTop + plotH;

  const timeX = (at: number) => timeWindow
    ? padLeft + timeWindowFraction(at, timeWindow.start, timeWindow.end) * plotW : padLeft;
  const xAt = (index: number) => {
    if (timeWindow) return timeX(items[index].at);
    const fraction = items.length > 1 ? index / (items.length - 1) : 0.5;
    return padLeft + fraction * plotW;
  };
  const yAt = (value: number) => {
    const span = scale.max - scale.min || 1;
    return padTop + (1 - (value - scale.min) / span) * plotH;
  };

  const spanSeconds = items.length > 1 ? Math.abs(items[items.length - 1].at - items[0].at) : 0;
  const tickCount = Math.max(3, Math.floor(plotW / 84));
  const xTicks = timeWindow
    ? timeWindowTicks(timeWindow.start, timeWindow.end, tickCount)
      .map((at) => ({ x: timeX(at), label: timeWindow.formatTick(at) }))
    : pickTickIndices(items.length, tickCount).map((index) => ({
      x: xAt(index),
      label: formatTime ? formatTime(items[index].at) : formatTimeTick(items[index].at, spanSeconds, locale),
    }));

  function handlePointer(event: PointerEvent<SVGSVGElement>) {
    const rect = event.currentTarget.getBoundingClientRect();
    const px = event.clientX - rect.left;
    if (px < padLeft - 8 || px > width - padRight + 8) {
      setActive(null);
      return;
    }
    const fraction = (px - padLeft) / plotW;
    setActive(timeWindow
      ? nearestTimeIndex(items, timeWindow.start + fraction * (timeWindow.end - timeWindow.start))
      : nearestBucketIndex(px, padLeft, plotW, items.length));
  }

  function handleKeyDown(event: KeyboardEvent<SVGSVGElement>) {
    if (event.key === "Escape") {
      setActive(null);
      return;
    }
    if (event.key === "ArrowRight") {
      event.preventDefault();
      setActive((current) => (current == null ? 0 : Math.min(items.length - 1, current + 1)));
    } else if (event.key === "ArrowLeft") {
      event.preventDefault();
      setActive((current) => (current == null ? items.length - 1 : Math.max(0, current - 1)));
    }
  }

  const activeIndex = active !== null && active < items.length ? active : null;
  const activeItem = activeIndex !== null ? items[activeIndex] : null;
  const activeX = activeIndex !== null ? xAt(activeIndex) : 0;
  const note = activeItem && tooltipNote ? tooltipNote(activeItem) : null;

  return (
    <figure className="statistics-chart">
      {header}
      <div className="chart-stage" ref={ref} style={{ height: `${height}px` }}>
        <svg
          width={width}
          height={height}
          viewBox={`0 0 ${width} ${height}`}
          role="img"
          tabIndex={0}
          aria-label={ariaLabel}
          className="chart-svg"
          onPointerMove={handlePointer}
          onPointerDown={handlePointer}
          onPointerLeave={() => setActive(null)}
          onBlur={() => setActive(null)}
          onKeyDown={handleKeyDown}
        >
          <defs>
            {plottedSeries.map((s) => (
              <linearGradient key={s.key} id={`${uid}-grad-${s.key}`} x1="0" y1="0" x2="0" y2="1">
                <stop offset="0%" stopColor={s.color} stopOpacity="0.22" />
                <stop offset="100%" stopColor={s.color} stopOpacity="0.01" />
              </linearGradient>
            ))}
            <clipPath id={`${uid}-clip`}>
              <rect x={padLeft} y={padTop - 2} width={plotW} height={plotH + 4} />
            </clipPath>
          </defs>

          {scale.ticks.map((tick, idx) => {
            const y = yAt(tick);
            const isBase = idx === 0;
            return (
              <g key={tick}>
                <line
                  x1={padLeft}
                  y1={y}
                  x2={padLeft + plotW}
                  y2={y}
                  className={isBase ? "chart-axis-line" : "chart-gridline"}
                />
                <text x={padLeft - 8} y={y} textAnchor="end" dominantBaseline="middle" className="chart-tick-label">
                  {tickLabels[idx]}
                </text>
              </g>
            );
          })}

          {xTicks.map(({ x, label }, pos) => {
            const anchor = pos === 0 ? "start" : pos === xTicks.length - 1 ? "end" : "middle";
            return (
              <text
                key={pos}
                x={x}
                y={height - 6}
                textAnchor={anchor}
                className="chart-tick-label"
              >
                {label}
              </text>
            );
          })}

          <g clipPath={`url(#${uid}-clip)`}>
            {plottedSeries.map((s) => {
              const showArea = s.area ?? (plottedSeries.length === 1 && !s.dashed);
              const geometry = buildLineSegments(
                items.map((item, idx) => {
                  const val = s.value(item);
                  return {
                    x: xAt(idx),
                    y: typeof val === "number" && Number.isFinite(val) ? yAt(val) : null,
                    breakBefore: !!timeWindow && idx > 0 && item.at - items[idx - 1].at > timeWindow.maxSampleGap,
                  };
                }),
                baselineY,
              );
              return (
                <g key={s.key}>
                  {showArea &&
                    geometry.areas.map((d, i) => (
                      <path key={i} d={d} fill={`url(#${uid}-grad-${s.key})`} stroke="none" />
                    ))}
                  {geometry.lines.map((d, i) => (
                    <path
                      key={i}
                      d={d}
                      fill="none"
                      stroke={s.color}
                      strokeWidth={s.dashed ? 1.5 : 2}
                      strokeDasharray={s.dashed ? "4 3" : undefined}
                      strokeOpacity={s.dashed ? 0.72 : 1}
                      strokeLinecap="round"
                      strokeLinejoin="round"
                    />
                  ))}
                  {geometry.isolated.map((point, i) => (
                    <circle
                      key={i}
                      cx={point.x}
                      cy={point.y}
                      r={s.dashed ? 2.5 : 3}
                      fill={s.color}
                      stroke="var(--panel)"
                      strokeWidth="1.5"
                    />
                  ))}
                </g>
              );
            })}
          </g>

          {activeIndex !== null && activeItem && (
            <g className="chart-crosshair" pointerEvents="none">
              <line x1={activeX} y1={padTop} x2={activeX} y2={baselineY} />
              {plottedSeries.map((s) => {
                const val = s.value(activeItem);
                if (typeof val !== "number" || !Number.isFinite(val)) return null;
                return (
                  <circle
                    key={s.key}
                    cx={activeX}
                    cy={yAt(val)}
                    r={s.dashed ? 3.5 : 4.5}
                    fill={s.color}
                    stroke="var(--panel)"
                    strokeWidth="2"
                  />
                );
              })}
            </g>
          )}
        </svg>

        {activeItem && (
          <div className="chart-tooltip" style={tooltipStyle(activeX, width)} role="status" aria-live="polite">
            <div className="chart-tooltip-time">
              {formatTime ? formatTime(activeItem.at) : new Date(activeItem.at * 1000).toLocaleString(locale, {
                month: "short",
                day: "numeric",
                hour: "2-digit",
                minute: "2-digit",
              })}
            </div>
            <div className="chart-tooltip-rows">
              {plottedSeries.filter((s) => s.inTooltip !== false).map((s) => (
                <div key={s.key} className="chart-tooltip-row">
                  <span className="chart-swatch" style={{ background: s.color }} aria-hidden="true" />
                  <span className="chart-tooltip-name">{s.label}</span>
                  <strong className="chart-tooltip-val">{s.format(s.value(activeItem))}</strong>
                </div>
              ))}
            </div>
            {note && <div className="chart-tooltip-note">{note}</div>}
          </div>
        )}
      </div>
    </figure>
  );
}

export function HourlyBarChart({
  title,
  items,
  locale,
  timeZone,
  formatValue,
  formatHourLabel,
  summary,
  emptyMessage,
  ariaLabel,
  height = 184,
  footer,
}: {
  title: string;
  items: readonly { at: number; value: number | null }[];
  locale: Locale;
  timeZone: string;
  formatValue: (value: number | null) => string;
  formatHourLabel: (at: number) => string;
  summary?: string;
  emptyMessage: string;
  ariaLabel: string;
  height?: number;
  footer?: ReactNode;
}) {
  const { ref, width } = useContainerWidth(720);
  const [active, setActive] = useState<number | null>(null);
  const numeric = items.flatMap((item) =>
    typeof item.value === "number" && Number.isFinite(item.value) ? [item.value] : [],
  );

  if (!items.length || !numeric.length) {
    return (
      <section className="panel stack" lang={locale} aria-label={ariaLabel}>
        <div className="chart-card-head">
          <span className="card-label">{title}</span>
        </div>
        <div className="chart-empty">
          <p>{emptyMessage}</p>
        </div>
        {footer}
      </section>
    );
  }

  const scale = niceScale(numeric, { zeroFloor: true, tickCount: 5 });
  const tickLabels = scale.ticks.map((tick) => formatCompactAxis(tick, locale, "percent"));
  const padLeft = axisGutter(tickLabels);
  const padRight = 12;
  const padTop = 10;
  const padBottom = 26;
  const plotW = Math.max(80, width - padLeft - padRight);
  const plotH = Math.max(60, height - padTop - padBottom);
  const baselineY = padTop + plotH;
  const slotW = plotW / items.length;
  const barGap = Math.max(2, Math.min(6, slotW * 0.18));
  const barW = Math.max(3, slotW - barGap);

  const xCenter = (index: number) => padLeft + (index + 0.5) * slotW;
  const yAt = (value: number) => {
    const span = scale.max - scale.min || 1;
    return padTop + (1 - (value - scale.min) / span) * plotH;
  };
  const xTickIndices = pickTickIndices(items.length, Math.max(4, Math.floor(plotW / 80)));

  function handlePointer(event: PointerEvent<SVGSVGElement>) {
    const rect = event.currentTarget.getBoundingClientRect();
    const px = event.clientX - rect.left;
    if (px < padLeft || px > padLeft + plotW) {
      setActive(null);
      return;
    }
    const idx = Math.max(0, Math.min(items.length - 1, Math.floor((px - padLeft) / slotW)));
    setActive(idx);
  }

  function handleKeyDown(event: KeyboardEvent<SVGSVGElement>) {
    if (event.key === "Escape") {
      setActive(null);
      return;
    }
    if (event.key === "ArrowRight") {
      event.preventDefault();
      setActive((current) => (current == null ? 0 : Math.min(items.length - 1, current + 1)));
    } else if (event.key === "ArrowLeft") {
      event.preventDefault();
      setActive((current) => (current == null ? items.length - 1 : Math.max(0, current - 1)));
    }
  }

  const activeIndex = active !== null && active < items.length ? active : null;
  const activeItem = activeIndex !== null ? items[activeIndex] : null;
  const activeX = activeIndex !== null ? xCenter(activeIndex) : 0;

  return (
    <section className="panel stack" lang={locale} aria-label={ariaLabel}>
      <div className="chart-card-head">
        <span className="card-label">{title}</span>
        {summary && <small className="chart-summary">{summary}</small>}
      </div>
      <div className="chart-stage" ref={ref} style={{ height: `${height}px` }}>
        <svg
          width={width}
          height={height}
          viewBox={`0 0 ${width} ${height}`}
          role="img"
          tabIndex={0}
          aria-label={ariaLabel}
          className="chart-svg"
          onPointerMove={handlePointer}
          onPointerDown={handlePointer}
          onPointerLeave={() => setActive(null)}
          onBlur={() => setActive(null)}
          onKeyDown={handleKeyDown}
        >
          {scale.ticks.map((tick, idx) => {
            const y = yAt(tick);
            return (
              <g key={tick}>
                <line
                  x1={padLeft}
                  y1={y}
                  x2={padLeft + plotW}
                  y2={y}
                  className={idx === 0 ? "chart-axis-line" : "chart-gridline"}
                />
                <text x={padLeft - 8} y={y} textAnchor="end" dominantBaseline="middle" className="chart-tick-label">
                  {tickLabels[idx]}
                </text>
              </g>
            );
          })}

          {activeIndex !== null && (
            <rect
              x={padLeft + activeIndex * slotW}
              y={padTop}
              width={slotW}
              height={plotH}
              className="chart-hover-band"
              pointerEvents="none"
            />
          )}

          {items.map((item, idx) => {
            if (item.value == null || !Number.isFinite(item.value)) return null;
            const bx = padLeft + idx * slotW + barGap / 2;
            const y = yAt(Math.max(scale.min, item.value));
            const rawH = Math.max(0, baselineY - y);
            const barH = item.value === 0 ? 2 : Math.max(2, rawH);
            const barY = baselineY - barH;
            const isHovered = activeIndex === idx;
            return (
              <rect
                key={item.at}
                x={bx}
                y={barY}
                width={barW}
                height={barH}
                rx={Math.min(3, barW / 2)}
                className={item.value === 0 ? "chart-bar-zero" : "chart-bar"}
                data-active={isHovered || undefined}
              />
            );
          })}

          {xTickIndices.map((idx, pos) => {
            const x = xCenter(idx);
            const anchor = pos === 0 ? "start" : pos === xTickIndices.length - 1 ? "end" : "middle";
            return (
              <text key={idx} x={x} y={height - 6} textAnchor={anchor} className="chart-tick-label">
                {formatTimeTick(items[idx].at, 24 * 3600, locale, timeZone)}
              </text>
            );
          })}
        </svg>

        {activeItem && (
          <div className="chart-tooltip" style={tooltipStyle(activeX, width)} role="status" aria-live="polite">
            <div className="chart-tooltip-time">{formatHourLabel(activeItem.at)}</div>
            <div className="chart-tooltip-rows">
              <div className="chart-tooltip-row">
                <span className="chart-swatch" style={{ background: "var(--chart-1)" }} aria-hidden="true" />
                <span className="chart-tooltip-name">{title}</span>
                <strong className="chart-tooltip-val">{formatValue(activeItem.value)}</strong>
              </div>
            </div>
          </div>
        )}
      </div>
      {footer}
    </section>
  );
}

export function DivergingBarChart<T extends { date: string }>({
  items,
  valueOf,
  formatDay,
  formatValue,
  tooltipMeta,
  locale,
  ariaLabel,
  height = 220,
}: {
  items: readonly T[];
  valueOf: (item: T) => number | null;
  formatDay: (date: string) => string;
  formatValue: (value: number | null) => string;
  tooltipMeta?: (item: T) => string | null;
  locale: Locale;
  ariaLabel: string;
  height?: number;
}) {
  const { ref, width } = useContainerWidth(720);
  const [active, setActive] = useState<number | null>(null);
  const numeric = items.flatMap((item) => {
    const v = valueOf(item);
    return typeof v === "number" && Number.isFinite(v) ? [v] : [];
  });
  const scale = niceScale(numeric.length ? numeric : [0], { includeZero: true, tickCount: 5 });
  const tickLabels = scale.ticks.map((tick) => formatCompactAxis(tick, locale, "signed"));
  const padLeft = axisGutter(tickLabels);
  const padRight = 12;
  const padTop = 10;
  const padBottom = 26;
  const plotW = Math.max(80, width - padLeft - padRight);
  const plotH = Math.max(60, height - padTop - padBottom);
  const slotW = items.length ? plotW / items.length : plotW;
  const barGap = Math.max(2, Math.min(6, slotW * 0.2));
  const barW = Math.max(3, slotW - barGap);

  const xCenter = (index: number) => padLeft + (index + 0.5) * slotW;
  const yAt = (value: number) => {
    const span = scale.max - scale.min || 1;
    return padTop + (1 - (value - scale.min) / span) * plotH;
  };
  const zeroY = yAt(0);
  const xTickIndices = pickTickIndices(items.length, Math.max(3, Math.floor(plotW / 100)));

  function handlePointer(event: PointerEvent<SVGSVGElement>) {
    if (!items.length) return;
    const rect = event.currentTarget.getBoundingClientRect();
    const px = event.clientX - rect.left;
    if (px < padLeft || px > padLeft + plotW) {
      setActive(null);
      return;
    }
    setActive(Math.max(0, Math.min(items.length - 1, Math.floor((px - padLeft) / slotW))));
  }

  function handleKeyDown(event: KeyboardEvent<SVGSVGElement>) {
    if (!items.length) return;
    if (event.key === "Escape") {
      setActive(null);
      return;
    }
    if (event.key === "ArrowRight") {
      event.preventDefault();
      setActive((current) => (current == null ? 0 : Math.min(items.length - 1, current + 1)));
    } else if (event.key === "ArrowLeft") {
      event.preventDefault();
      setActive((current) => (current == null ? items.length - 1 : Math.max(0, current - 1)));
    }
  }

  const activeIndex = active !== null && active < items.length ? active : null;
  const activeItem = activeIndex !== null ? items[activeIndex] : null;
  const activeVal = activeItem ? valueOf(activeItem) : null;
  const activeX = activeIndex !== null ? xCenter(activeIndex) : 0;
  const meta = activeItem && tooltipMeta ? tooltipMeta(activeItem) : null;

  return (
    <div className="chart-stage" ref={ref} style={{ height: `${height}px` }}>
      <svg
        width={width}
        height={height}
        viewBox={`0 0 ${width} ${height}`}
        role="img"
        tabIndex={0}
        aria-label={ariaLabel}
        className="chart-svg"
        onPointerMove={handlePointer}
        onPointerDown={handlePointer}
        onPointerLeave={() => setActive(null)}
        onBlur={() => setActive(null)}
        onKeyDown={handleKeyDown}
      >
        {scale.ticks.map((tick, idx) => {
          const y = yAt(tick);
          const isZero = tick === 0;
          return (
            <g key={tick}>
              <line
                x1={padLeft}
                y1={y}
                x2={padLeft + plotW}
                y2={y}
                className={isZero ? "chart-zero-line" : "chart-gridline"}
              />
              <text x={padLeft - 8} y={y} textAnchor="end" dominantBaseline="middle" className="chart-tick-label">
                {tickLabels[idx]}
              </text>
            </g>
          );
        })}

        {activeIndex !== null && (
          <rect
            x={padLeft + activeIndex * slotW}
            y={padTop}
            width={slotW}
            height={plotH}
            className="chart-hover-band"
            pointerEvents="none"
          />
        )}

        {items.map((item, idx) => {
          const val = valueOf(item);
          if (val == null || !Number.isFinite(val)) return null;
          const bx = padLeft + idx * slotW + barGap / 2;
          const isHovered = activeIndex === idx;
          if (val === 0) {
            return (
              <rect
                key={item.date}
                x={bx}
                y={zeroY - 1}
                width={barW}
                height={2}
                className="chart-bar-zero"
                data-active={isHovered || undefined}
              />
            );
          }
          const top = val > 0 ? yAt(val) : zeroY;
          const barH = Math.max(2, Math.abs(yAt(val) - zeroY));
          return (
            <rect
              key={item.date}
              x={bx}
              y={top}
              width={barW}
              height={barH}
              rx={Math.min(3, barW / 2)}
              className={val < 0 ? "chart-bar-loss" : "chart-bar-gain"}
              data-active={isHovered || undefined}
            />
          );
        })}

        {xTickIndices.map((idx, pos) => {
          const x = xCenter(idx);
          const anchor = pos === 0 ? "start" : pos === xTickIndices.length - 1 ? "end" : "middle";
          return (
            <text key={idx} x={x} y={height - 6} textAnchor={anchor} className="chart-tick-label">
              {formatDay(items[idx].date)}
            </text>
          );
        })}
      </svg>

      {activeItem && (
        <div className="chart-tooltip" style={tooltipStyle(activeX, width)} role="status" aria-live="polite">
          <div className="chart-tooltip-time">{formatDay(activeItem.date)}</div>
          <div className="chart-tooltip-rows">
            <div className="chart-tooltip-row">
              <span
                className="chart-swatch"
                style={{ background: activeVal != null && activeVal < 0 ? "var(--loss)" : "var(--gain)" }}
                aria-hidden="true"
              />
              <strong className="chart-tooltip-val">{formatValue(activeVal)}</strong>
            </div>
          </div>
          {meta && <div className="chart-tooltip-note">{meta}</div>}
        </div>
      )}
    </div>
  );
}
