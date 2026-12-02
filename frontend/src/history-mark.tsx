import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { api, post } from "./lib/api";
import { historyCopy } from "./lib/history-copy";
import { useLiveView } from "./lib/live-views";
import { useCopy, useLocale } from "./lib/locale";
import { useSession } from "./lib/session";
import { Button } from "./components/ui/button";
import { RequestErrorText } from "./request-error-text";

export type Mark = {
  id: string;
  name: string;
  at: number;
  characters: { id: number; name: string; server: string }[];
};

export function useHistoryMarks(active: boolean) {
  const scope = useSession().data?.cache_scope ?? null;
  const queryKey = ["history-marks", scope];
  const enabled = active && scope !== null;
  const live = useLiveView({ topic: "history_marks" }, queryKey, enabled);
  return useQuery({
    queryKey,
    queryFn: ({ signal }) => api<{ marks: Mark[] }>("/api/history/marks", { signal }),
    meta: { characterAccess: true },
    enabled,
    refetchInterval: enabled && !live ? 10000 : false,
    refetchOnWindowFocus: !live,
  });
}

export default function MarkButton({
  characters,
  csrf,
  onView,
  initialOpen = false,
  onCancel,
}: {
  characters: number[];
  csrf: string;
  onView?: (id: string) => void;
  initialOpen?: boolean;
  onCancel?: () => void;
}) {
  const t = useCopy(historyCopy);
  const locale = useLocale();
  const [open, setOpen] = useState(initialOpen);
  const cache = useQueryClient();
  const [id, setId] = useState(() => crypto.randomUUID());
  const create = useMutation({
    mutationFn: (name: string) =>
      post<Pick<Mark, "id" | "name" | "at">>("/api/history/marks", csrf, {
        id,
        name,
        characters,
      }),
    onSuccess: () => {
      setOpen(false);
      void cache.invalidateQueries({ queryKey: ["history-marks"] });
    },
  });
  if (open)
    return (
      <form
        className="actions"
        lang={locale}
        aria-label={t("markNow")}
        onSubmit={(event) => {
          event.preventDefault();
          const name = String(
            new FormData(event.currentTarget).get("name") ?? "",
          ).trim();
          if (name) create.mutate(name);
        }}
      >
        <label>
          {t("markName")} <input name="name" required maxLength={80} autoFocus />
        </label>
        <Button type="submit" disabled={create.isPending}>
          {t("saveMark")}
        </Button>
        <Button
          type="button"
          variant="outline"
          disabled={create.isPending}
          onClick={onCancel ?? (() => setOpen(false))}
        >
          {t("cancel")}
        </Button>
        {create.error && <span role="alert"><RequestErrorText error={create.error} /></span>}
      </form>
    );
  const saved = create.data;
  return (
    <div className="actions" lang={locale}>
      <Button
        variant="outline"
        disabled={characters.length === 0 || characters.length > 100}
        onClick={() => {
          create.reset();
          setId(crypto.randomUUID());
          setOpen(true);
        }}
      >
        {t("markNow")}
      </Button>
      {saved && (onView ? (
        <Button variant="link" onClick={() => onView(saved.id)}>
          {t("viewSinceMark", { name: saved.name })}
        </Button>
      ) : (
        <Link to="/history" search={{ mark: saved.id }}>
          {t("viewSinceMark", { name: saved.name })}
        </Link>
      ))}
    </div>
  );
}
