export type ColumnWidthLimits = { min: number; max: number };

const defaultWidths: Record<string, number> = {
  character: 164,
  server: 110,
  status: 112,
  level: 72,
  hp: 106,
  xp_rate: 94,
  camp: 128,
  last_report: 104,
  zone: 138,
  vitals: 170,
  xp_per_hour: 114,
  xp_percent: 92,
  level_eta_seconds: 110,
  gold: 128,
  gold_per_hour: 114,
  sp_per_hour: 114,
  kill_count: 88,
  kills_per_hour: 110,
  session_deaths: 90,
  botting_seconds: 116,
  job: 126,
  job_goods: 158,
  premium: 126,
  vip: 110,
  ping: 90,
  inventory: 122,
};

export function defaultColumnWidth(column: string) {
  return Object.hasOwn(defaultWidths, column) ? defaultWidths[column] : 112;
}

export function clampColumnWidth(width: number, limits: ColumnWidthLimits) {
  return Math.min(limits.max, Math.max(limits.min, Math.round(width)));
}

export function keyboardColumnWidth(key: string, current: number, limits: ColumnWidthLimits) {
  switch (key) {
    case "ArrowLeft": return clampColumnWidth(current - 8, limits);
    case "ArrowRight": return clampColumnWidth(current + 8, limits);
    case "Home": return limits.min;
    case "End": return limits.max;
    case "Enter": return null;
  }
}

export function withColumnWidth(widths: Record<string, number>, column: string, width: number | null) {
  const updated = { ...widths };
  if (width === null || width === defaultColumnWidth(column)) delete updated[column];
  else updated[column] = width;
  return updated;
}
