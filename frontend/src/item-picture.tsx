import { useEffect, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { api, ApiError, type EquipmentRequirements, type ItemFacts } from "./lib/api";
import { equipmentStatKeys, sameEquipmentStats } from "./lib/equipment-stats";
import { useLiveView } from "./lib/live-views";
import { itemPictureCopy, pictureItemName } from "./lib/item-picture-copy";
import { copyFor, useLocale } from "./lib/locale";
import type { CardItem, CardTarget } from "./item-card";
import { Button } from "./components/ui/button";
import { SharePicture } from "./picture-links";
import { RequestErrorText } from "./request-error-text";

type Details = {
  item: CardItem;
  character: string;
  can_share: boolean;
  fingerprint: string;
};

function sameRequirements(expected: EquipmentRequirements | undefined, current: EquipmentRequirements | undefined) {
  const earlier = expected?.masteries ?? [];
  const latest = current?.masteries ?? [];
  return expected?.race === current?.race && expected?.gender === current?.gender && expected?.level === current?.level
    && earlier.length === latest.length && earlier.every(({ id, name, level }, index) =>
      id === latest[index]?.id && name === latest[index]?.name && level === latest[index]?.level);
}

function sameItem(expected: CardItem, current: CardItem) {
  return (Object.keys(expected) as (keyof CardItem)[]).every((key) => {
    if (key === "name" && expected.name_known === false) return current.name_known === false;
    if (key === "facts") {
      return (Object.keys(expected.facts ?? {}) as (keyof ItemFacts)[]).every((fact) => {
        if (fact === "base_stats") return sameEquipmentStats(expected.facts?.base_stats, current.facts?.base_stats);
        if (fact === "requirements") return sameRequirements(expected.facts?.requirements, current.facts?.requirements);
        return expected.facts?.[fact] === current.facts?.[fact];
      });
    }
    if (key === "blue_options") return expected.blue_options === current.blue_options;
    if (key === "stat_values") return !expected.stat_values || sameEquipmentStats(expected.stat_values, current.stat_values);
    if (key === "stat_rolls") {
      return !expected.stat_rolls || equipmentStatKeys.every((stat) => expected.stat_rolls?.[stat] === current.stat_rolls?.[stat]);
    }
    if (key === "blue_attributes") {
      const previous = expected.blue_attributes ?? [];
      const latest = current.blue_attributes ?? [];
      return previous.length === latest.length && previous.every((attribute, index) =>
        attribute.id === latest[index]?.id && attribute.label === latest[index]?.label);
    }
    return !(key in current) || expected[key] == null || expected[key] === current[key];
  });
}

export default function ItemPicture({
  target,
  item,
}: {
  target: CardTarget;
  item: CardItem;
}) {
  const locale = useLocale();
  const t = copyFor(itemPictureCopy, locale);
  const [theme, setTheme] = useState("dark");
  const [showName, setShowName] = useState(false);
  const [copyResult, setCopyResult] = useState<{ blob: Blob; status: "pictureCopied" | "copyPictureUnavailable" }>();
  const path = `/api/characters/${target.character}/cards/${target.source}/${target.index}`;
  const detailKey = ["item-card", path];
  const live = useLiveView({ topic: "item_card", ...target }, detailKey, true);
  const details = useQuery({
    queryKey: detailKey,
    queryFn: ({ signal }) => api<Details>(path, { signal }),
    meta: { characterAccess: true },
    retry: false, gcTime: 0, refetchOnWindowFocus: !live, refetchInterval: live ? false : 2500,
  });
  const matches = !!details.data && sameItem(item, details.data.item);
  const query = new URLSearchParams({
    theme,
    locale,
    show_name: String(showName),
    expected: details.data?.fingerprint ?? "",
  });
  const image = useQuery({
    queryKey: ["item-picture", path, query.toString()],
    meta: { characterAccess: true },
    enabled: matches && !details.error,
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
  const error = details.error || image.error;
  const changed = (details.data && !matches) || (image.error instanceof ApiError && image.error.status === 409);
  const available =
    matches && !error && preview && preview.blob === image.data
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
        <p role="alert">{t("changed")}</p>
      ) : error ? (
        <p role="alert" lang={error instanceof ApiError ? "en" : undefined}>
          {error instanceof ApiError ? <RequestErrorText error={error} /> : t("unavailable")}
        </p>
      ) : available ? (
        <>
          <img
            src={available.url}
            alt={showName && details.data
              ? t("namedPreviewAlt", { item: pictureItemName(item, locale), character: details.data.character })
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
      {details.data?.can_share && matches && !details.error && (
        <SharePicture
          key={details.data.fingerprint}
          path={path}
          fingerprint={details.data.fingerprint}
          theme={theme}
          showName={showName}
          locale={locale}
          ready={!!available}
        />
      )}
    </section>
  );
}
