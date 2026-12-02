export function latestPreferenceRevision<Value extends { revision: number }>(
  current: Value | undefined, incoming: Value,
): Value {
  // HTTP and socket responses may arrive out of order.
  return current && current.revision > incoming.revision ? current : incoming;
}
