import { useState } from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { post } from "./lib/api";
import { Button } from "./components/ui/button";

export type Mark = {
  id: string;
  name: string;
  at: number;
  characters: { id: number; name: string; server: string }[];
};
export default function MarkButton({
  characters,
  csrf,
  onView,
}: {
  characters: number[];
  csrf: string;
  onView?: (id: string) => void;
}) {
  const [open, setOpen] = useState(false);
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
        aria-label="Mark now"
        onSubmit={(event) => {
          event.preventDefault();
          const name = String(
            new FormData(event.currentTarget).get("name") ?? "",
          ).trim();
          if (name) create.mutate(name);
        }}
      >
        <label>
          Mark name <input name="name" required maxLength={80} autoFocus />
        </label>
        <Button type="submit" disabled={create.isPending}>
          Save mark
        </Button>
        <Button
          type="button"
          variant="outline"
          disabled={create.isPending}
          onClick={() => setOpen(false)}
        >
          Cancel
        </Button>
        {create.error && <span role="alert">{create.error.message}</span>}
      </form>
    );
  const saved = create.data;
  return (
    <div className="actions">
      <Button
        variant="outline"
        disabled={characters.length === 0 || characters.length > 100}
        onClick={() => {
          create.reset();
          setId(crypto.randomUUID());
          setOpen(true);
        }}
      >
        Mark now
      </Button>
      {saved && (onView ? (
        <Button variant="link" onClick={() => onView(saved.id)}>
          View history since {saved.name}
        </Button>
      ) : (
        <Link to="/history" search={{ mark: saved.id }}>
          View history since {saved.name}
        </Link>
      ))}
    </div>
  );
}
