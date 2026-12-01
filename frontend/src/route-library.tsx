import { useState } from "react";
import { useQuery, useMutation, useQueryClient } from "@tanstack/react-query";
import { api, post } from "./lib/api";
import { Button } from "./components/ui/button";
import { useSession } from "./lib/session";

type Entry = { id: number; name: string; created_at: number };
type Library = { server: string; scripts: Entry[] };
export type FareSource = { calculation: string } | { library: number };

export function useRouteLibrary(character: number, enabled = true) {
  return useQuery({
    queryKey: ["route-library", character],
    meta: { characterAccess: true },
    queryFn: () => api<Library>(`/api/characters/${character}/routes`),
    enabled,
  });
}

export function RouteLibrary({
  character,
  script,
  fareSource,
  canSave,
  onLoad,
  busy,
}: {
  character: number;
  script: string;
  fareSource?: FareSource;
  canSave: boolean;
  onLoad: (id: number) => void;
  busy: boolean;
}) {
  const session = useSession();
  const csrf = session.data?.csrf_token ?? "";
  const editable = !!csrf && !session.data?.user?.locked;
  const [open, setOpen] = useState(false);
  const [name, setName] = useState("");
  const [selected, setSelected] = useState(0);
  const [confirm, setConfirm] = useState(false);
  const cache = useQueryClient();
  const url = `/api/characters/${character}/routes`;
  const library = useRouteLibrary(character, open);
  const active = library.data?.scripts.find((s) => s.id === selected);
  const refresh = () =>
    cache.invalidateQueries({ queryKey: ["route-library"] });
  const save = useMutation({
    mutationFn: () => post<Entry>(url, csrf, { name, script, fare_source: fareSource }),
    onSuccess: async (entry) => {
      setSelected(entry.id);
      setConfirm(false);
      setName("");
      await refresh();
    },
  });
  const remove = useMutation({
    mutationFn: (id: number) =>
      api<void>(`${url}/${id}`, {
        method: "DELETE",
        headers: { "X-CSRF-Token": csrf },
      }),
    onSuccess: async () => {
      setSelected(0);
      setConfirm(false);
      save.reset();
      await refresh();
    },
  });
  const pending = save.isPending || remove.isPending || busy;
  const error = save.error || remove.error || library.error;
  return (
    <details
      className="route-library"
      onToggle={(e) => setOpen(e.currentTarget.open)}
    >
      <summary>Saved scripts</summary>
      {open && (
        <>
          {library.data && <p>Your scripts for {library.data.server}</p>}
          <form
            onSubmit={(e) => {
              e.preventDefault();
              remove.reset();
              save.mutate();
            }}
          >
            <label>
              Script name{" "}
              <input
                value={name}
                maxLength={80}
                disabled={!editable || pending}
                onChange={(e) => {
                  setName(e.target.value);
                  save.reset();
                }}
              />
            </label>
            <Button
              type="submit"
              variant="outline"
              disabled={!editable || pending || !canSave || !name.trim()}
            >
              Save script
            </Button>
          </form>
          {library.data?.scripts.length ? (
            <div className="actions">
              <label>
                Saved script{" "}
                <select
                  value={active?.id ?? 0}
                  disabled={pending}
                  onChange={(e) => {
                    setSelected(Number(e.target.value));
                    setConfirm(false);
                    remove.reset();
                  }}
                >
                  <option value={0}>Choose a script</option>
                  {library.data.scripts.map((s) => (
                    <option key={s.id} value={s.id}>
                      {s.name}
                    </option>
                  ))}
                </select>
              </label>
              <Button
                variant="outline"
                disabled={!active || pending}
                onClick={() => {
                  if (active) onLoad(active.id);
                }}
              >
                Load script
              </Button>
              {editable &&
                active &&
                (confirm ? (
                  <>
                    <Button
                      variant="outline"
                      disabled={pending}
                      onClick={() => remove.mutate(active.id)}
                    >
                      Confirm delete
                    </Button>
                    <Button
                      variant="outline"
                      disabled={pending}
                      onClick={() => setConfirm(false)}
                    >
                      Cancel
                    </Button>
                  </>
                ) : (
                  <Button
                    variant="outline"
                    disabled={pending}
                    onClick={() => setConfirm(true)}
                  >
                    Delete script
                  </Button>
                ))}
            </div>
          ) : (
            library.data && <p>No saved scripts for this server.</p>
          )}
          {save.isSuccess && <p role="status">Script saved.</p>}
          {remove.isSuccess && <p role="status">Script deleted.</p>}
          {error && <p role="alert">{error.message}</p>}
        </>
      )}
    </details>
  );
}
