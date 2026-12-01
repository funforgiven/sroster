import assert from "node:assert/strict";
import { test } from "node:test";
import { consoleLogRequest, visibleConsoleReporter } from "../src/lib/console-scope.ts";

test("console reporter IDs follow current roster access", () => {
  const reporters = [{ id: 21 }, { id: 42 }];
  assert.equal(visibleConsoleReporter(reporters, "42"), "42");
  assert.equal(visibleConsoleReporter(reporters.slice(0, 1), "42"), "");
  assert.equal(visibleConsoleReporter([], "21"), "");
  assert.equal(visibleConsoleReporter(reporters, ""), "");
});

test("clear and restore affect the selected reporter and source filters", () => {
  const shown = { events: true, commands: true, log: true };
  const categories = new Set(["gold", "experience"]);
  const cleared = new Map<string, string>();
  const selected = consoleLogRequest("21", shown, categories, cleared);
  assert.deepEqual(Object.fromEntries(new URLSearchParams(selected.query)), {
    source: "all", log_categories: "experience,gold", character: "21",
  });
  cleared.set(selected.scope, "321.-40");
  const reordered = consoleLogRequest("21", shown, new Set(["experience", "gold"]), cleared);
  assert.equal(reordered.after, "321.-40");
  assert.equal(new URLSearchParams(reordered.query).get("after"), "321.-40");

  for (const other of [
    consoleLogRequest("", shown, categories, cleared),
    consoleLogRequest("42", shown, categories, cleared),
    consoleLogRequest("21", { ...shown, commands: false }, categories, cleared),
    consoleLogRequest("21", shown, new Set(["gold"]), cleared),
  ]) {
    assert.equal(other.after, undefined);
    assert.equal(new URLSearchParams(other.query).get("after"), null);
  }
  cleared.delete(selected.scope);
  assert.equal(consoleLogRequest("21", shown, categories, cleared).query, selected.query);
});

test("turning all sources off requests an empty log feed", () => {
  const shown = { events: false, commands: false, log: false };
  const request = consoleLogRequest("", shown, new Set(["gold"]), new Map());
  assert.deepEqual(Object.fromEntries(new URLSearchParams(request.query)), {
    source: "log", log_categories: "",
  });
});
