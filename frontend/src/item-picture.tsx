import { useEffect, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { ApiError } from "./lib/api";
import type { CardDetails } from "./lib/item-card";
import { itemPictureCopy, pictureItemName } from "./lib/item-picture-copy";
import { copyFor, useLocale } from "./lib/locale";
import { Button } from "./components/ui/button";
import { SharePicture } from "./picture-links";
import { RequestErrorText } from "./request-error-text";

export default function ItemPicture({
  path,
  details,
}: {
  path: string;
  details: CardDetails;
}) {
  const { item, fingerprint } = details;
  const locale = useLocale();
  const t = copyFor(itemPictureCopy, locale);
  const [theme, setTheme] = useState("dark");
  const [showName, setShowName] = useState(false);
  const [copyResult, setCopyResult] = useState<{ blob: Blob; status: "pictureCopied" | "copyPictureUnavailable" }>();
  const query = new URLSearchParams({
    theme,
    locale,
    show_name: String(showName),
    expected: fingerprint,
  });
  const image = useQuery({
    queryKey: ["item-picture", path, query.toString()],
    meta: { characterAccess: true },
    retry: (attempt, error) => attempt < 3 && !(error instanceof ApiError && error.status < 500),
    queryFn: async ({ signal }) => {
      const response = await fetch(path + "/picture?" + query, {
        credentials: "same-origin",
        cache: "no-store",
        signal,
      });
      if (!response.ok) {
        const body = await response.json().catch(() => null);
        throw typeof body?.error === "string" ? new ApiError(response.status, body.error) : new Error();
      }
      return response.blob();
    },
    gcTime: 0,
  });
  const [preview, setPreview] = useState<{ blob: Blob; url: string } | null>(
    null,
  );
  useEffect(() => {
    const blob = image.data;
    if (!blob) return;
    const url = URL.createObjectURL(blob);
    setPreview({ blob, url });
    return () => URL.revokeObjectURL(url);
  }, [image.data]);
  const error = image.error;
  const changed = error instanceof ApiError && error.status === 409;
  const available =
    !error && preview && preview.blob === image.data
      ? preview
      : null;
  return (
    <section className="item-picture" lang={locale} aria-label={t("title")}>
      <label>
        {t("pictureTheme")}{" "}
        <select
          value={theme}
          onChange={(e) => {
            setTheme(e.target.value);
            setCopyResult(undefined);
          }}
        >
          <option value="dark">{t("dark")}</option>
          <option value="light">{t("light")}</option>
        </select>
      </label>
      <label>
        <input
          type="checkbox"
          checked={showName}
          onChange={(e) => {
            setShowName(e.target.checked);
            setCopyResult(undefined);
          }}
        />{" "}
        {t("includeName")}
      </label>
      {changed ? (
        <p role="status">{t("changed")}</p>
      ) : error ? (
        <p role="alert">
          {error instanceof ApiError ? <RequestErrorText error={error} /> : t("unavailable")}
        </p>
      ) : available ? (
        <>
          <img
            src={available.url}
            alt={showName
              ? t("namedPreviewAlt", { item: pictureItemName(item, locale), character: details.character })
              : t("previewAlt", { item: pictureItemName(item, locale) })}
          />
          <div className="actions">
            <a
              className="item-download"
              href={available.url}
              download="sroster-item.png"
            >
              {t("download")}
            </a>
            <Button
              variant="outline"
              size="sm"
              onClick={async () => {
                try {
                  await navigator.clipboard.write([
                    new ClipboardItem({ "image/png": available.blob }),
                  ]);
                  setCopyResult({ blob: available.blob, status: "pictureCopied" });
                } catch {
                  setCopyResult({ blob: available.blob, status: "copyPictureUnavailable" });
                }
              }}
            >
              {t("copyPicture")}
            </Button>
          </div>
        </>
      ) : (
        <p role="status">{t("preparing")}</p>
      )}
      {copyResult && copyResult.blob === available?.blob && <p role="status">{t(copyResult.status)}</p>}
      {details.can_share && (
        <SharePicture
          key={fingerprint}
          path={path}
          fingerprint={fingerprint}
          theme={theme}
          showName={showName}
          locale={locale}
          ready={!!available}
        />
      )}
    </section>
  );
}
