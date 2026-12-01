import { useState } from "react";
import { useQuery, useMutation, useQueryClient } from "@tanstack/react-query";
import { api, post } from "./lib/api";
import { Button } from "./components/ui/button";
import { useCopy, useLocale } from "./lib/locale";
import { routeCopy } from "./lib/route-copy";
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
  const locale = useLocale();
  const t = useCopy(routeCopy);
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
      lang={locale}
    >
      <summary>{t("savedScripts")}</summary>
      {open && (
        <>
          {library.isPending && <p role="status">{t("loadingScripts")}</p>}
          {library.data && <p>{t("serverScripts", { server: library.data.server })}</p>}
          <form
            onSubmit={(e) => {
              e.preventDefault();
              remove.reset();
              save.mutate();
            }}
          >
            <label>
              {t("scriptName")}{" "}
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
              {t("saveScript")}
            </Button>
          </form>
          {library.data?.scripts.length ? (
            <div className="actions">
              <label>
                {t("savedScript")}{" "}
                <select
                  value={active?.id ?? 0}
                  disabled={pending}
                  onChange={(e) => {
                    setSelected(Number(e.target.value));
                    setConfirm(false);
                    remove.reset();
                  }}
                >
                  <option value={0}>{t("chooseScript")}</option>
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
                {t("loadScript")}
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
                      {t("confirmDelete")}
                    </Button>
                    <Button
                      variant="outline"
                      disabled={pending}
                      onClick={() => setConfirm(false)}
                    >
                      {t("cancel")}
                    </Button>
                  </>
                ) : (
                  <Button
                    variant="outline"
                    disabled={pending}
                    onClick={() => setConfirm(true)}
                  >
                    {t("deleteScript")}
                  </Button>
                ))}
            </div>
          ) : (
            library.data && <p>{t("noScripts")}</p>
          )}
          {save.isSuccess && <p role="status">{t("scriptSaved")}</p>}
          {remove.isSuccess && <p role="status">{t("scriptDeleted")}</p>}
          {error && <p role="alert" lang="en">{error.message}</p>}
        </>
      )}
    </details>
  );
}
