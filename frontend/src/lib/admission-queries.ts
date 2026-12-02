import type { QueryClient } from "@tanstack/react-query";

export const admissionListKey = (scope: string | null) => ["admissions", scope] as const;
export const admissionReviewCountKey = (scope: string | null) => ["admission-review-count", scope] as const;

export function invalidateAdmissions(client: QueryClient, scope: string) {
  return Promise.all([
    client.invalidateQueries({ queryKey: admissionListKey(scope), exact: true }),
    client.invalidateQueries({ queryKey: admissionReviewCountKey(scope), exact: true }),
  ]);
}
