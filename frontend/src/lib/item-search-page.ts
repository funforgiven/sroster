export function previousItemSearchPage(offset: number, page?: { places: number; previous_offset?: number | null }) {
  if (offset === 0) return null;
  const previous = page?.previous_offset;
  if (previous != null && Number.isSafeInteger(previous) && previous >= 0 && previous < offset) return previous;
  // Older receivers omit the target. Use their full matching count if known.
  const pageSize = 50;
  return page && offset >= page.places
    ? Math.floor(Math.max(0, page.places - 1) / pageSize) * pageSize
    : Math.max(0, offset - pageSize);
}
