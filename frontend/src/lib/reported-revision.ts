import { useEffect, useRef } from "react";

// A report can announce a new revision before its HTTP projection is available.
// Keep the query keyed by the resource and refresh it in place when polling.
export function useReportedRevision(
  resource: readonly unknown[], revisions: readonly unknown[], polling: boolean, refetch: () => Promise<unknown>,
) {
  const key = JSON.stringify(resource);
  const revision = JSON.stringify(revisions);
  const previous = useRef({ key, revision });
  useEffect(() => {
    const last = previous.current;
    previous.current = { key, revision };
    if (polling && last.key === key && last.revision !== revision) void refetch();
  }, [key, revision, polling, refetch]);
}
