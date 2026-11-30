import { useState } from "react";
import { useMutation } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { post } from "./lib/api";
import { useSession } from "./lib/session";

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
  onPreview,
  onFit,
}: {
  character: number;
  onPreview: (route: RoutePreview | null) => void;
  onFit: () => void;
}) {
  const session = useSession();
  const [script, setScript] = useState("");
  const [copyStatus, setCopyStatus] = useState("");
  const preview = useMutation({
    mutationFn: (text: string) =>
      post<RoutePreview>(
        `/api/characters/${character}/routes/preview`,
        session.data?.csrf_token ?? "",
        { script: text },
      ),
  });
  const route = preview.data;
  function edit(value: string) {
    setScript(value);
    preview.reset();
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
      <form
        onSubmit={(e) => {
          e.preventDefault();
          preview.mutate(script, { onSuccess: onPreview });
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
            {route.teleports} {route.teleports === 1 ? "teleport" : "teleports"} · {route.wait_ms / 1000} s waiting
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
    </details>
  );
}
