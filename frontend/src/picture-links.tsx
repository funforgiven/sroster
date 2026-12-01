import { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { api, post } from "./lib/api";
import { Button } from "./components/ui/button";
import { itemPictureCopy, pictureItemName } from "./lib/item-picture-copy";
import { copyFor, localeNames, useLocale, type Locale } from "./lib/locale";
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
  const [theme, setTheme] = useState(entry.theme);
  const [name, setName] = useState(entry.show_name);
  const [pictureLanguage, setPictureLanguage] = useState(entry.locale ?? "en");
  const mutation = useMutation({
    mutationFn: async (action: "update" | "revoke") => {
      if (action === "update")
        return update(entry.id, csrf, entry.revision, {
          theme,
          show_name: name,
          locale: pictureLanguage,
        });
      return api<void>(`/api/picture-links/${entry.id}`, {
        method: "DELETE",
        headers: { "X-CSRF-Token": csrf },
      });
    },
    onSettled: () => client.invalidateQueries({ queryKey: ["picture-links"] }),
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
        <select value={theme} onChange={(e) => setTheme(e.target.value)}>
          <option value="dark">{t("dark")}</option>
          <option value="light">{t("light")}</option>
        </select>
      </label>
      <label>
        {t("pictureLanguage")}{" "}
        <select value={pictureLanguage} onChange={(e) => setPictureLanguage(e.target.value as Locale)}>
          {(Object.keys(localeNames) as Locale[]).map((name) => (
            <option key={name} value={name} lang={name}>{localeNames[name]}</option>
          ))}
        </select>
      </label>
      <label>
        <input
          type="checkbox"
          checked={name}
          onChange={(e) => setName(e.target.checked)}
        />{" "}
        {t("showName")}
      </label>
      <div className="actions">
        <Button
          size="sm"
          variant="outline"
          disabled={name === entry.show_name && theme === entry.theme && pictureLanguage === (entry.locale ?? "en")}
          onClick={() => mutation.mutate("update")}
        >
          {t("update")}
        </Button>
        <Button
          size="sm"
          variant="outline"
          onClick={() => mutation.mutate("revoke")}
        >
          {t("revoke")}
        </Button>
      </div>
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
  const list = useQuery({
    queryKey: ["picture-links", character],
    meta: { characterAccess: true },
    queryFn: () =>
      api<{ links: Entry[] }>(`/api/characters/${character}/picture-links`),
    enabled: open,
    refetchInterval: open ? 10000 : false,
  });
  return (
    <details
      className="picture-links"
      lang={locale}
      onToggle={(e) => setOpen(e.currentTarget.open)}
    >
      <summary>{t("sharedPictures")}</summary>
      {open &&
        (list.error ? (
          <p role="alert"><RequestErrorText error={list.error} /></p>
        ) : list.data?.links.length ? (
          list.data.links.map((l) => (
            <ManagedPicture
              key={`${l.id}/${l.revision}`}
              entry={l}
              csrf={csrf}
            />
          ))
        ) : list.data ? (
          <p>{t("empty")}</p>
        ) : (
          <p role="status">{t("loadingLinks")}</p>
        ))}
    </details>
  );
}
