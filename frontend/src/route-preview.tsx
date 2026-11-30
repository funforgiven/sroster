import { useState } from "react";
import { useMutation } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { api, post } from "./lib/api";
import { useSession } from "./lib/session";
import { RouteLibrary } from "./route-library";
import { NativeRoute, type DestinationDraft } from "./native-route";

type Waypoint = { line: number; x: number; y: number; z: number };
export type RoutePreview = {
  legs: Waypoint[][];
  distance: number;
  estimated_seconds: number;
  wait_ms: number;
  teleports: number;
  skipped_lines: number[];
};

export function RouteScript({
  character,
  script,
  setScript,
  onPreview,
  onFit,
  native,
}: {
  character: number;
  script: string;
  setScript: (value: string) => void;
  onPreview: (route: RoutePreview | null) => void;
  onFit: () => void;
  native?: {
    region: number;
    walking: boolean;
    teleports: boolean;
    destination: DestinationDraft;
    setDestination: (destination: DestinationDraft) => void;
  };
}) {
  const session = useSession();
  const [copyStatus, setCopyStatus] = useState("");
  const [route, setRoute] = useState<RoutePreview | null>(null);
  const url = `/api/characters/${character}/routes`;
  const preview = useMutation({
    mutationFn: async (source: string | number) => {
      const text =
        typeof source === "string"
          ? source
          : (await api<{ script: string }>(`${url}/${source}`)).script;
      const route = await post<RoutePreview>(
        `${url}/preview`,
        session.data?.csrf_token ?? "",
        { script: text },
      );
      return { text, route };
    },
  });
  function publishPreview(text: string, next: RoutePreview) {
    setScript(text);
    setRoute(next);
    onPreview(next);
  }
  function show(source: string | number) {
    setRoute(null);
    onPreview(null);
    setCopyStatus("");
    preview.mutate(source, {
      onSuccess: ({ text, route }) => publishPreview(text, route),
    });
  }
  function edit(value: string) {
    setScript(value);
    preview.reset();
    setRoute(null);
    onPreview(null);
    setCopyStatus("");
  }
  function download() {
    const url = URL.createObjectURL(
      new Blob([script], { type: "text/plain;charset=utf-8" }),
    );
    const anchor = document.createElement("a");
    anchor.href = url;
    anchor.download = "route.txt";
    anchor.click();
    window.setTimeout(() => URL.revokeObjectURL(url), 1000);
  }
  return (
    <details className="route-script">
      <summary>Route script</summary>
      {native && (
        <NativeRoute
          key={`${native.region}/${native.walking}/${native.teleports}`}
          {...native}
          character={character}
          previewBusy={preview.isPending}
          onUse={(text, next) => {
            preview.reset();
            setCopyStatus("");
            publishPreview(text, next);
          }}
        />
      )}
      <form
        onSubmit={(e) => {
          e.preventDefault();
          show(script);
        }}
      >
        <label>
          phBot script
          <textarea
            value={script}
            rows={5}
            maxLength={65536}
            disabled={preview.isPending}
            onChange={(e) => edit(e.target.value)}
            placeholder={
              "walk,6434,1096,-32\nwait,1000\nwalk,168,97,988,1195,-32"
            }
          />
        </label>
        <div className="actions">
          <Button
            type="submit"
            disabled={
              !script.trim() || preview.isPending || !session.data?.csrf_token
            }
          >
            Show on map
          </Button>
          {script && (
            <Button
              type="button"
              variant="outline"
              disabled={preview.isPending}
              onClick={() => edit("")}
            >
              Clear script
            </Button>
          )}
        </div>
      </form>
      {preview.error && <p role="alert">{preview.error.message}</p>}
      {route && (
        <>
          <p role="status">
            {Math.round(route.distance)} units ·{" "}
            {Math.round(route.estimated_seconds)} s estimated ·{" "}
            {route.teleports} {route.teleports === 1 ? "teleport" : "teleports"}{" "}
            · {route.wait_ms / 1000} s waiting
          </p>
          {route.skipped_lines.length > 0 && (
            <p>
              Unrecognized script lines skipped in preview:{" "}
              {route.skipped_lines.join(", ")}
            </p>
          )}
          <div className="actions">
            <Button variant="outline" onClick={onFit}>
              Fit route
            </Button>
            <Button
              variant="outline"
              onClick={async () => {
                try {
                  await navigator.clipboard.writeText(script);
                  setCopyStatus("Script copied.");
                } catch {
                  setCopyStatus(
                    "Copy unavailable. Select the script text to copy it.",
                  );
                }
              }}
            >
              Copy script
            </Button>
            <Button variant="outline" onClick={download}>
              Download script
            </Button>
          </div>
          {copyStatus && <p role="status">{copyStatus}</p>}
        </>
      )}
      <RouteLibrary
        character={character}
        script={script}
        canSave={!!route}
        busy={preview.isPending}
        onLoad={show}
      />
    </details>
  );
}
