export function reorderLayoutRows<Row extends { kind: string }>(rows: Row[], from: string, to: string): Row[] | null {
  if (from === to) return null;
  const source = rows.findIndex(({ kind }) => kind === from);
  const target = rows.findIndex(({ kind }) => kind === to);
  if (source < 0 || target < 0) return null;

  const next = rows.slice();
  const [row] = next.splice(source, 1);
  next.splice(target, 0, row);
  return next;
}
