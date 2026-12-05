import { readableQueryData } from "./api.ts";

export function previousPageOffset(offset: number, matchCount?: number, suppliedOffset?: number | null) {
  if (offset === 0) return null;
  if (suppliedOffset != null && Number.isSafeInteger(suppliedOffset) && suppliedOffset >= 0 && suppliedOffset < offset) {
    return suppliedOffset;
  }
  // Older receivers omit the target. Use their full matching count if known.
  const pageSize = 50;
  return matchCount !== undefined && Number.isSafeInteger(matchCount) && matchCount >= 0 && offset >= matchCount
    ? Math.floor(Math.max(0, matchCount - 1) / pageSize) * pageSize
    : Math.max(0, offset - pageSize);
}

export function currentPageResult<Page>(
  query: { data: Page | undefined; isFetchedAfterMount: boolean; error: unknown }, live: boolean,
): Page | undefined {
  // A cached page may describe stock or access from before the latest navigation.
  return live || query.isFetchedAfterMount ? readableQueryData(query) : undefined;
}
