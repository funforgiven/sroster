import assert from "node:assert/strict";
import { test } from "node:test";
import { QueryClient, QueryObserver } from "@tanstack/react-query";
import { ApiError } from "../src/lib/api.ts";
import { dashboardQueryCache } from "../src/lib/query-cache.ts";
import { LiveViews } from "../src/lib/live-views.ts";
import { currentPageResult, previousPageOffset } from "../src/lib/offset-pagination.ts";

test("offset pages can return directly to the remaining page after results shrink", () => {
  assert.equal(previousPageOffset(150, 77, 50), 50);
  assert.equal(previousPageOffset(100, 50, 0), 0);
  assert.equal(previousPageOffset(50, 0, 0), 0);
  assert.equal(previousPageOffset(0, 0, null), null);
});

test("an older receiver's matching count recovers pages and keeps the previous control usable while loading", () => {
  assert.equal(previousPageOffset(150, 51), 50);
  assert.equal(previousPageOffset(100, 50), 0);
  assert.equal(previousPageOffset(100, 101), 50);
  assert.equal(previousPageOffset(100, 51, 100), 50);
  assert.equal(previousPageOffset(50), 0);
  assert.equal(previousPageOffset(100, -3), 50);
});

test("a recovered offset waits for the destination response instead of reopening its cached rows", async () => {
  type Page = { items: string[]; previous_offset: number };
  const client = new QueryClient();
  const key = (offset: number) => ["items", "friend-session", `source=carried&q=blade&offset=${offset}`];
  const observer = new QueryObserver<Page>(client, { queryKey: key(100), enabled: false });
  const unsubscribe = observer.subscribe(() => {});
  try {
    client.setQueryData(key(50), { items: ["withdrawn", "remaining"], previous_offset: 0 });
    client.setQueryData(key(100), { items: [], previous_offset: 50 });
    assert.equal(currentPageResult(observer.getCurrentResult(), true)?.previous_offset, 50);

    let resolveRead!: (page: Page) => void;
    const read = new Promise<Page>((resolve) => { resolveRead = resolve; });
    observer.setOptions({ queryKey: key(50), queryFn: () => read, enabled: false });
    const pending = observer.refetch();
    assert.deepEqual(observer.getCurrentResult().data?.items, ["withdrawn", "remaining"]);
    assert.equal(currentPageResult(observer.getCurrentResult(), false), undefined);
    client.setQueryData(key(100), { items: ["delayed old page"], previous_offset: 50 });
    assert.equal(currentPageResult(observer.getCurrentResult(), false), undefined);
    resolveRead({ items: ["remaining"], previous_offset: 0 });
    await pending;
    assert.deepEqual(currentPageResult(observer.getCurrentResult(), false)?.items, ["remaining"]);
  } finally {
    unsubscribe();
    client.clear();
  }
});

test("revisiting a page waits for its new socket frame and accepts a confirmed empty result", () => {
  const client = new QueryClient();
  const first = ["public-market", "anonymous", "offset=0"];
  const second = ["public-market", "anonymous", "offset=50"];
  const observer = new QueryObserver<{ listings: string[] }>(client, { queryKey: first, enabled: false });
  const unsubscribe = observer.subscribe(() => {});
  try {
    client.setQueryData(first, { listings: ["former listing"] });
    observer.setOptions({ queryKey: second, enabled: false });
    observer.setOptions({ queryKey: first, enabled: false });
    assert.equal(currentPageResult(observer.getCurrentResult(), false), undefined);
    client.setQueryData(first, { listings: [] });
    assert.deepEqual(currentPageResult(observer.getCurrentResult(), true), { listings: [] });
  } finally {
    unsubscribe();
    client.clear();
  }
});

test("a dashboard access change immediately tells filtered streams to discard their connection", () => {
  const views = new LiveViews();
  const topic = { topic: "character", character: 1 } as const;
  const stop = views.add(topic, () => {});
  views.receive(topic, { name: "Last visible name" });
  let restarted = 0;
  const unsubscribe = views.onAccessChange(() => {
    restarted++;
    const remove = views.add(topic, () => assert.fail("An old snapshot was replayed"));
    remove();
  });
  views.resetAccess();
  assert.equal(restarted, 1);
  unsubscribe();
  views.resetAccess();
  assert.equal(restarted, 1);
  stop();
});

test("an open result page keeps its rows and paging controls during fallback and forgets a denied response", async () => {
  const client = new QueryClient({ queryCache: dashboardQueryCache() });
  const rows = { items: ["blade"], previous_offset: 0, next: 100 };
  let status = 200;
  const observer = new QueryObserver(client, {
    queryKey: ["items", "friend-session", "q=blade&offset=50"],
    enabled: false,
    retry: false,
    queryFn: async () => {
      if (status !== 200) throw new ApiError(status, "Could not retrieve items");
      return rows;
    },
  });
  const stop = observer.subscribe(() => {});
  try {
    const opened = currentPageResult(await observer.refetch(), false);
    assert.deepEqual(opened, rows);
    status = 503;
    const interrupted = await observer.refetch();
    assert.equal(interrupted.isRefetchError, true);
    assert.equal(currentPageResult(interrupted, false), opened);
    assert.equal(currentPageResult(interrupted, true), opened);

    status = 403;
    assert.equal(currentPageResult(await observer.refetch(), true), undefined);
    status = 503;
    assert.equal(currentPageResult(await observer.refetch(), false), undefined);
    status = 200;
    assert.deepEqual(currentPageResult(await observer.refetch(), false), rows);
  } finally {
    stop();
    client.clear();
  }
});
