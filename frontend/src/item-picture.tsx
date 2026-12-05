import { useEffect, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { apiResponse, ApiError, readableQueryData } from "./lib/api";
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
  const source = path + "/picture?" + query;
  const image = useQuery({
    queryKey: ["item-picture", path, query.toString()],
    meta: { characterAccess: true },
    retry: (attempt, error) => attempt < 3 && !(error instanceof ApiError && error.status < 500),
    queryFn: async ({ signal }) => {
      const response = await apiResponse(source, { signal });
      return response.blob();
    },
    gcTime: 0,
  });
  const [preview, setPreview] = useState<{ source: string; blob: Blob; url: string } | null>(
    null,
  );
  const blob = readableQueryData(image);
  useEffect(() => {
    if (!blob) {
      setPreview(null);
      return;
    }
    const url = URL.createObjectURL(blob);
    setPreview({ source, blob, url });
    return () => URL.revokeObjectURL(url);
  }, [blob, source]);
  const error = image.error;
  const changed = error instanceof ApiError && error.status === 409;
  // A successful refetch creates a new Blob even for the same PNG. Keep the
  // existing image mounted while its replacement object URL is prepared.
  const available = blob && preview?.source === source ? preview : null;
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
      ) : error && !available ? (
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
          ready={!!available && !error}
        />
      )}
    </section>
  );
}
