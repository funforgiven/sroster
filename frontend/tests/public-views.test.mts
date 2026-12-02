import assert from "node:assert/strict";
import { test } from "node:test";
import { QueryClient, QueryObserver } from "@tanstack/react-query";
import { itemArtOptions } from "../src/lib/item-art.ts";
import { publicFallbackOptions, storePublicSnapshot } from "../src/lib/public.ts";

type View = { name: string };
const valid = (view: View) => typeof view?.name === "string";
const token = "a".repeat(43);
const secondToken = "b".repeat(43);

test("shared item images use only the link bearer and isolate the same icon across links", async (context) => {
  const client = new QueryClient();
  context.after(() => client.clear());
  const url = "/api/public/profile/icons/" + "a".repeat(64);
  const request = context.mock.method(globalThis, "fetch", async (path: string, options: RequestInit) => {
    assert.equal(path, url);
    assert.equal(options.credentials, "omit");
    assert.equal(options.cache, "no-store");
    assert.equal(options.referrerPolicy, "no-referrer");
    assert.equal(options.redirect, "error");
    const bearer = new Headers(options.headers).get("Authorization");
    if (bearer === "Bearer " + token) {
      return new Response(new Uint8Array([137, 80, 78, 71]), { headers: { "Content-Type": "image/png" } });
    }
    assert.equal(bearer, "Bearer " + secondToken);
    return new Response(null, { status: 404 });
  });
  const allowed = itemArtOptions(url, token);
  const withdrawn = itemArtOptions(url, secondToken);
  assert.equal(itemArtOptions(null, token).enabled, false);
  const png = await client.fetchQuery(allowed);
  assert.equal(png?.type, "image/png");
  assert.equal(client.getQueryData(withdrawn.queryKey), undefined);
  await assert.rejects(client.fetchQuery(withdrawn));
  assert.equal(client.getQueryData(withdrawn.queryKey), undefined);
  assert.equal(request.mock.callCount(), 2);
});

test("an HTTP denial clears just its public link and prevents a late socket frame", async (context) => {
  const client = new QueryClient();
  context.after(() => client.clear());
  const key = ["public-profile", token] as const;
  const secondKey = ["public-profile", secondToken] as const;
  const view = { name: "Blade" };
  let status = 200;
  const fetch = context.mock.method(globalThis, "fetch", async (path: string, options: RequestInit) => {
    assert.equal(path, "/api/public/profile");
    assert.equal(options.credentials, "omit");
    assert.equal(options.cache, "no-store");
    assert.equal(options.referrerPolicy, "no-referrer");
    assert.equal(new Headers(options.headers).get("Authorization"), `Bearer ${token}`);
    return Response.json(status === 200 ? view : { error: "Unavailable" }, { status });
  });
  const options = publicFallbackOptions(key, "/api/public/profile", valid, 10_000, false);
  assert.equal(options.refetchIntervalInBackground, true);
  const observer = new QueryObserver(client, options);
  context.after(observer.subscribe(() => {}));
  assert.deepEqual((await observer.refetch()).data, view);
  assert.equal(storePublicSnapshot(client, secondKey, { name: "Wizard" }), true);

  status = 404;
  const denied = await observer.refetch();
  assert.equal(denied.isSuccess, true);
  assert.equal(denied.data, null);
  assert.equal(storePublicSnapshot(client, key, view), false);
  assert.equal(client.getQueryData(key), null);
  assert.deepEqual(client.getQueryData(secondKey), { name: "Wizard" });
  const requests = fetch.mock.callCount();
  await client.invalidateQueries({ queryKey: key, exact: true });
  assert.equal(fetch.mock.callCount(), requests);
});

test("a socket denial cancels a pending anonymous response", async (context) => {
  const client = new QueryClient();
  context.after(() => client.clear());
  const key = ["public-stream", token] as const;
  let signal: AbortSignal | null | undefined;
  let respond!: (response: Response) => void;
  context.mock.method(globalThis, "fetch", (_path: string, options: RequestInit) => {
    signal = options.signal;
    return new Promise<Response>((resolve) => { respond = resolve; });
  });
  const options = publicFallbackOptions(key, "/api/public/stream", valid, () => 3000, false);
  const observer = new QueryObserver(client, options);
  context.after(observer.subscribe(() => {}));
  const pending = observer.refetch();
  assert.equal(signal?.aborted, false);

  assert.equal(storePublicSnapshot(client, key, null), true);
  assert.equal(signal?.aborted, true);
  respond(Response.json({ name: "Late frame" }));
  await pending;
  assert.equal(observer.getCurrentResult().data, null);
  assert.equal(storePublicSnapshot(client, key, { name: "Late frame" }), false);
});

test("a temporary HTTP failure can recover through a later socket frame", async (context) => {
  const client = new QueryClient();
  context.after(() => client.clear());
  const key = ["public-profile", token] as const;
  let status = 503;
  context.mock.method(globalThis, "fetch", async () => Response.json({ error: "Unavailable" }, { status }));
  const observer = new QueryObserver(client, publicFallbackOptions(key, "/api/public/profile", valid, 10_000, false));
  context.after(observer.subscribe(() => {}));
  assert.equal((await observer.refetch()).isError, true);
  status = 200;
  assert.equal((await observer.refetch()).isError, true);
  const recovered = { name: "Blade" };
  assert.equal(storePublicSnapshot(client, key, recovered), true);
  assert.deepEqual(observer.getCurrentResult().data, recovered);
  assert.equal(observer.getCurrentResult().isError, false);
});
