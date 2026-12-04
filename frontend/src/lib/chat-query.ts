import { useEffect, useState } from "react";
import { readableQueryData } from "./api.ts";

// The inboxes and composer mount under their session, character and pairing keys.
// Cached chat can be opened only after a successful read in this mounted view.
export function useConfirmedChatData<T>(query: {
  data: T | undefined; error: unknown; isSuccess: boolean; isFetchedAfterMount: boolean;
}) {
  const [confirmed, setConfirmed] = useState(false);
  const data = readableQueryData(query);
  const opened = query.isFetchedAfterMount && query.isSuccess;
  useEffect(() => {
    if (opened) setConfirmed(true);
    else if (data === undefined || !query.isFetchedAfterMount) setConfirmed(false);
  }, [data, opened, query.isFetchedAfterMount]);
  return query.isFetchedAfterMount && (opened || confirmed) ? data : undefined;
}
