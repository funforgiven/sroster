import { useNavigate, useSearch } from "@tanstack/react-router";
import { characterTabParam, selectedCharacterTab, type TabbedCharacterPanel } from "./character-tabs";

export function useCharacterTab<Panel extends TabbedCharacterPanel>(id: string, panel: Panel) {
  const tab = useSearch({ from: "/characters/$id", select: (search) => search.panel === panel ? search.tab : undefined });
  const navigate = useNavigate();
  const value = selectedCharacterTab(panel, tab);
  function select(next: string) {
    if (next === value) return;
    const tab = characterTabParam(panel, next);
    if (tab === undefined && next !== selectedCharacterTab(panel, undefined)) return;
    void navigate({ to: "/characters/$id", params: { id }, search: { panel, tab }, resetScroll: false });
  }
  return [value, select] as const;
}
