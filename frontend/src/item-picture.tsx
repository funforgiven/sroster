import { useEffect, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { api, type ItemFacts } from "./lib/api";
import type { CardItem, CardTarget } from "./item-card";
import { Button } from "./components/ui/button";
import { SharePicture } from "./picture-links";

type Details = {
  item: CardItem;
  character: string;
  can_share: boolean;
  fingerprint: string;
};

function sameItem(expected: CardItem, current: CardItem) {
  return (Object.keys(expected) as (keyof CardItem)[]).every((key) => {
    if (key === "facts") {
      return (Object.keys(expected.facts ?? {}) as (keyof ItemFacts)[]).every((fact) =>
        expected.facts?.[fact] === current.facts?.[fact]);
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
  const [theme, setTheme] = useState("dark");
  const [showName, setShowName] = useState(false);
  const [status, setStatus] = useState("");
  const path = `/api/characters/${target.character}/cards/${target.source}/${target.index}`;
  const details = useQuery({
    queryKey: ["item-card", path],
    queryFn: () => api<Details>(path),
    meta: { characterAccess: true },
    staleTime: 0,
  });
  const matches = !!details.data && sameItem(item, details.data.item);
  const query = new URLSearchParams({
    theme,
    show_name: String(showName),
    expected: details.data?.fingerprint ?? "",
  });
  const image = useQuery({
    queryKey: ["item-picture", path, query.toString()],
    meta: { characterAccess: true },
    enabled: matches,
    queryFn: async ({ signal }) => {
      const response = await fetch(path + "/picture?" + query, {
        credentials: "same-origin",
        cache: "no-store",
        signal,
      });
      if (!response.ok)
        throw new Error(
          (await response.json().catch(() => null))?.error ??
            "Picture unavailable.",
        );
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
  const available =
    matches && !error && preview && preview.blob === image.data
      ? preview
      : null;
  return (
    <section className="item-picture" aria-label="Item picture">
      <label>
        Picture theme{" "}
        <select
          value={theme}
          onChange={(e) => {
            setTheme(e.target.value);
            setStatus("");
          }}
        >
          <option value="dark">Dark</option>
          <option value="light">Light</option>
        </select>
      </label>
      <label>
        <input
          type="checkbox"
          checked={showName}
          onChange={(e) => {
            setShowName(e.target.checked);
            setStatus("");
          }}
        />{" "}
        Include character name
      </label>
      {error ? (
        <p role="alert">{error.message}</p>
      ) : details.data && !matches ? (
        <p role="alert">The item changed. Reopen its card.</p>
      ) : available ? (
        <>
          <img
            src={available.url}
            alt={`${item.name} item picture${showName ? " for " + details.data?.character : ""}`}
          />
          <div className="actions">
            <a
              className="item-download"
              href={available.url}
              download="sroster-item.png"
            >
              Download PNG
            </a>
            <Button
              variant="outline"
              size="sm"
              onClick={async () => {
                try {
                  await navigator.clipboard.write([
                    new ClipboardItem({ "image/png": available.blob }),
                  ]);
                  setStatus("Picture copied.");
                } catch {
                  setStatus(
                    "Clipboard unavailable. Use Download PNG to save the picture.",
                  );
                }
              }}
            >
              Copy picture
            </Button>
          </div>
        </>
      ) : (
        <p role="status">Preparing picture…</p>
      )}
      {status && <p role="status">{status}</p>}
      {details.data?.can_share && matches && !details.error && (
        <SharePicture
          key={details.data.fingerprint}
          path={path}
          fingerprint={details.data.fingerprint}
          theme={theme}
          showName={showName}
          ready={!!available}
        />
      )}
    </section>
  );
}
