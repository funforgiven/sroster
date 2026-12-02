export type ColumnWidthLimits = { min: number; max: number };
type ColumnTrack = { column: string; width: number };

export function compactRosterWidth(width: number | null): width is number {
  return width !== null && width > 0 && width <= 760;
}

export function fitRosterColumns(
  tracks: readonly ColumnTrack[], required: readonly string[], available: number | null, controls: number,
): readonly ColumnTrack[] {
  if (!compactRosterWidth(available)) return tracks;
  const mandatory = tracks.filter(({ column }) => required.includes(column));
  const budget = Math.max(0, available - controls);
  const mandatoryWidth = mandatory.reduce((total, track) => total + track.width, 0);
  if (mandatoryWidth > budget) {
    const minimum = Math.min(64, Math.floor(budget / mandatory.length));
    const flex = (budget - minimum * mandatory.length) / (mandatoryWidth - minimum * mandatory.length);
    return mandatory.map(({ column, width }) => ({
      column, width: minimum + Math.floor((width - minimum) * flex),
    }));
  }
  let optional = budget - mandatoryWidth;
  return tracks.filter(({ column, width }) => {
    if (required.includes(column)) return true;
    if (width > optional) return false;
    optional -= width;
    return true;
  });
}

const defaultWidths: Record<string, number> = {
  character: 164,
  server: 110,
  status: 112,
  level: 82,
  hp: 106,
  xp_rate: 114,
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

const growthWeights: Record<string, number> = {
  character: 2.4,
  camp: 2.0,
  zone: 1.6,
  vitals: 1.5,
  job_goods: 1.5,
  server: 1.4,
  gold: 1.4,
  xp_rate: 1.5,
  hp: 1.2,
  inventory: 1.1,
  status: 0.5,
  level: 0.35,
  ping: 0.4,
  kill_count: 0.5,
  session_deaths: 0.45,
};

export function distributeRosterColumns(
  tracks: readonly ColumnTrack[],
  available: number | null,
  controls: number,
): readonly ColumnTrack[] {
  if (available === null || compactRosterWidth(available) || tracks.length === 0) return tracks;
  const total = tracks.reduce((sum, track) => sum + track.width, controls);
  const surplus = Math.floor(available - total);
  if (surplus <= 0) return tracks;
  const weights = tracks.map(({ column }) => (Object.hasOwn(growthWeights, column) ? growthWeights[column] : 1));
  const weightSum = weights.reduce((sum, weight) => sum + weight, 0);
  let assigned = 0;
  const expanded = tracks.map((track, index) => {
    const share = Math.floor((surplus * weights[index]) / weightSum);
    assigned += share;
    return { column: track.column, width: track.width + share };
  });
  let remainder = surplus - assigned;
  if (remainder > 0) {
    const order = weights
      .map((weight, index) => ({ weight, index }))
      .sort((a, b) => b.weight - a.weight);
    for (let i = 0; i < order.length && remainder > 0; i++) {
      expanded[order[i].index].width += 1;
      remainder -= 1;
    }
  }
  return expanded;
}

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
