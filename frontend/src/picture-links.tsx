import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { api, post, readableQueryData } from "./lib/api";
import { Button } from "./components/ui/button";
import { itemPictureCopy, pictureItemName } from "./lib/item-picture-copy";
import { copyFor, localeNames, useLocale, type Locale } from "./lib/locale";
import { useLiveView } from "./lib/live-views";
import { useSession } from "./lib/session";
import { RequestErrorText } from "./request-error-text";

type Appearance = { theme: string; show_name: boolean; locale: Locale };
type Entry = Appearance & {
  id: number;
  name: string;
  name_known?: boolean | null;
  revision: number;
  expires_at: number;
};
type Issued = { id: number; url: string; revision: number; expires_at: number };
type Draft = Appearance & { revision: number };
type ManagementAction = { action: "update"; draft: Draft } | { action: "revoke" };

function update(
  id: number,
  csrf: string,
  revision: number,
  appearance: Appearance,
) {
  return api<void>(`/api/picture-links/${id}`, {
    method: "PUT",
    headers: { "Content-Type": "application/json", "X-CSRF-Token": csrf },
    body: JSON.stringify({ ...appearance, revision }),
  });
}

export function SharePicture({
  path,
  fingerprint,
  theme,
  showName,
  locale,
  ready,
}: {
  path: string;
  fingerprint: string;
  theme: string;
  showName: boolean;
  locale: Locale;
  ready: boolean;
}) {
  const t = copyFor(itemPictureCopy, locale);
  const session = useSession();
  const client = useQueryClient();
  const csrf = session.data?.csrf_token ?? "";
  const [requestId] = useState(() => crypto.randomUUID());
  const [issued, setIssued] = useState<Issued | null>(null);
  const [message, setMessage] = useState<"sharedUpdated" | "linkCopied" | "linkCopyUnavailable">();
  const mutation = useMutation({
    mutationFn: async () => {
      const appearance = { theme, show_name: showName, locale };
      if (!issued)
        return post<Issued>(path + "/links", csrf, {
          ...appearance,
          expected: fingerprint,
          request_id: requestId,
        });
      await update(issued.id, csrf, issued.revision, appearance);
      return { ...issued, revision: issued.revision + 1 };
    },
    onSuccess: async (next) => {
      setIssued(next);
      setMessage(issued ? "sharedUpdated" : undefined);
      await client.invalidateQueries({ queryKey: ["picture-links"] });
    },
  });
  return (
    <div className="item-picture-share">
      <Button
        size="sm"
        disabled={
          !ready || mutation.isPending || !csrf || session.data?.user?.locked
        }
        onClick={() => mutation.mutate()}
      >
        {t(issued ? "updateShared" : "share")}
      </Button>
      {issued && (
        <>
          <a href={issued.url} target="_blank" rel="noreferrer">
            {t("openShared")}
          </a>
          <Button
            size="sm"
            variant="outline"
            onClick={async () => {
              try {
                await navigator.clipboard.writeText(issued.url);
                setMessage("linkCopied");
              } catch {
                setMessage("linkCopyUnavailable");
              }
            }}
          >
            {t("copyLink")}
          </Button>
          <small>
            {t("expires", { time: new Date(issued.expires_at * 1000).toLocaleString(locale) })}
          </small>
        </>
      )}
      {message && <p role="status">{t(message)}</p>}
      {mutation.error && <p role="alert"><RequestErrorText error={mutation.error} /></p>}
    </div>
  );
}

function ManagedPicture({ entry, csrf }: { entry: Entry; csrf: string }) {
  const locale = useLocale();
  const t = copyFor(itemPictureCopy, locale);
  const client = useQueryClient();
  const session = useSession();
  const [draft, setDraft] = useState<Draft>();
  const latest: Draft = {
    theme: entry.theme, show_name: entry.show_name, locale: entry.locale ?? "en",
    revision: entry.revision,
  };
  const values = draft ?? latest;
  const stale = values.revision !== latest.revision;
  function edit(change: Partial<Appearance>) {
    const next = { ...values, ...change };
    setDraft(next.theme === latest.theme && next.show_name === latest.show_name
      && next.locale === latest.locale ? undefined : next);
  }
  const mutation = useMutation({
    mutationFn: async (request: ManagementAction) => {
      const { action } = request;
      if (action === "update")
        return update(entry.id, csrf, request.draft.revision, {
          theme: request.draft.theme,
          show_name: request.draft.show_name,
          locale: request.draft.locale,
        });
      return api<void>(`/api/picture-links/${entry.id}`, {
        method: "DELETE",
        headers: { "X-CSRF-Token": csrf },
      });
    },
    onSettled: async (_data, error) => {
      await client.invalidateQueries({ queryKey: ["picture-links"] });
      if (!error) setDraft(undefined);
    },
  });
  return (
    <fieldset
      disabled={mutation.isPending || !csrf || session.data?.user?.locked}
    >
      <legend>{pictureItemName(entry, locale)}</legend>
      <small>
        {t("expires", { time: new Date(entry.expires_at * 1000).toLocaleString(locale) })}
      </small>
      <label>
        {t("sharedTheme")}{" "}
        <select value={values.theme} disabled={stale} onChange={(e) => edit({ theme: e.target.value })}>
          <option value="dark">{t("dark")}</option>
          <option value="light">{t("light")}</option>
        </select>
      </label>
      <label>
        {t("pictureLanguage")}{" "}
        <select value={values.locale} disabled={stale} onChange={(e) => edit({ locale: e.target.value as Locale })}>
          {(Object.keys(localeNames) as Locale[]).map((name) => (
            <option key={name} value={name} lang={name}>{localeNames[name]}</option>
          ))}
        </select>
      </label>
      <label>
        <input
          type="checkbox"
          checked={values.show_name}
          disabled={stale}
          onChange={(e) => edit({ show_name: e.target.checked })}
        />{" "}
        {t("showName")}
      </label>
      <div className="actions">
        <Button
          size="sm"
          variant="outline"
          disabled={!draft || stale}
          onClick={() => draft && mutation.mutate({ action: "update", draft })}
        >
          {t("update")}
        </Button>
        {stale && <Button size="sm" variant="outline" onClick={() => {
          mutation.reset();
          setDraft(undefined);
        }}>{t("discardAndLoad")}</Button>}
        <Button
          size="sm"
          variant="outline"
          onClick={() => mutation.mutate({ action: "revoke" })}
        >
          {t("revoke")}
        </Button>
      </div>
      {stale && <p role="status">{t("settingsChanged")}</p>}
      {mutation.error && <p role="alert"><RequestErrorText error={mutation.error} /></p>}
    </fieldset>
  );
}

export function PictureLinks({
  character,
  csrf,
}: {
  character: string;
  csrf: string;
}) {
  const locale = useLocale();
  const t = copyFor(itemPictureCopy, locale);
  const [open, setOpen] = useState(false);
  const queryKey = ["picture-links", character];
  const live = useLiveView({ topic: "picture_links", character: Number(character) }, queryKey, open);
  const list = useQuery({
    queryKey,
    meta: { characterAccess: true },
    queryFn: ({ signal }) =>
      api<{ links: Entry[] }>(`/api/characters/${character}/picture-links`, { signal }),
    enabled: open,
    refetchInterval: open && !live ? 10000 : false,
    refetchOnWindowFocus: !live,
  });
  const data = readableQueryData(list);
  return (
    <details
      className="picture-links"
      lang={locale}
      onToggle={(e) => setOpen(e.currentTarget.open)}
    >
      <summary>{t("sharedPictures")}</summary>
      {open &&
        (!data && list.error ? (
          <p role="alert"><RequestErrorText error={list.error} /></p>
        ) : data?.links.length ? (
          data.links.map((l) => (
            <ManagedPicture
              key={l.id}
              entry={l}
              csrf={csrf}
            />
          ))
        ) : data ? (
          <p>{t("empty")}</p>
        ) : (
          <p role="status">{t("loadingLinks")}</p>
        ))}
    </details>
  );
}
