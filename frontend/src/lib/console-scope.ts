export function visibleConsoleReporter(reporters: readonly { id: number }[], selected: string): string {
  return reporters.some((reporter) => String(reporter.id) === selected) ? selected : "";
}

export function consoleLogRequest(
  reporter: string,
  shown: { events: boolean; commands: boolean; log: boolean },
  categories: ReadonlySet<string>,
  cleared: ReadonlyMap<string, string>,
  topics?: readonly string[],
) {
  const source = shown.events
    ? (shown.commands ? "all" : "events")
    : shown.commands ? "commands" : "log";
  const nativeCategories = shown.log ? [...categories].sort().join(",") : "";
  const params = new URLSearchParams({ source });
  if (shown.log || source === "log") {
    params.set("log_categories", nativeCategories);
  }
  if (topics) params.set("topics", [...topics].sort().join(","));
  if (reporter) params.set("character", reporter);
  const scope = params.toString();
  const after = cleared.get(scope);
  if (after) params.set("after", after);
  const emptySelection: "chooseLogCategories" | "chooseLogSources" | "chooseTopics" | null =
    topics?.length === 0 ? "chooseTopics" : source !== "log" || nativeCategories ? null : (shown.log ? "chooseLogCategories" : "chooseLogSources");
  return { scope, after, query: params.toString(), emptySelection };
}
