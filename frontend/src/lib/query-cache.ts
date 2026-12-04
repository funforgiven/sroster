import { QueryCache } from "@tanstack/react-query";
import { rejectsCachedData } from "./api.ts";

export function dashboardQueryCache() {
  return new QueryCache({
    onError(error, query) {
      // Forget a rejected snapshot even if the next refetch fails transiently.
      if (query.state.data !== undefined && rejectsCachedData(error)) {
        query.setState({ data: undefined, dataUpdatedAt: 0 });
      }
    },
  });
}
