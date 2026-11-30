import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { Button } from "./components/ui/button";
import { api } from "./lib/api";
import { galleryPath, surfaceNames, useGalleryChange, type OwnPublication, type Surface } from "./lib/layout-gallery";
import { deviceNames, type Device } from "./lib/overview-layouts";
import { useSession } from "./lib/session";

export function StopUsingLayout({ id, disabled = false, onStop }: {
  id: string; disabled?: boolean; onStop?: () => void;
}) {
  const { locked, change } = useGalleryChange();
  return <>
    <Button variant="outline" disabled={disabled || locked || change.isPending}
      onClick={() => change.mutate({ url: `${galleryPath}/${id}/use`, method: "DELETE" }, { onSuccess: onStop })}>
      Stop using
    </Button>
    <Link to="/layouts/$id" params={{ id }}>View shared layout</Link>
    {change.error && <span role="alert">{change.error.message}</span>}
  </>;
}

export function ShareLayout({ source, surface, device, disabled = false }: {
  source?: { id: string; name: string }; surface: Surface; device: Device; disabled?: boolean;
}) {
  const [open, setOpen] = useState(false);
  const [screen, setScreen] = useState(device);
  const [confirm, setConfirm] = useState(false);
  const session = useSession();
  const { locked, change } = useGalleryChange();
  const scope = session.data?.cache_scope ?? "guest";
  const mine = useQuery({
    queryKey: ["layout-gallery", scope, "mine"],
    queryFn: () => api<{ entries: OwnPublication[] }>(`${galleryPath}/mine`),
    enabled: open && !!source && !!session.data?.user,
  });
  const existing = mine.data?.entries.find((entry) => entry.surface === surface && entry.source === source?.id && entry.device === screen);
  const active = open && !!source;
  const saving = locked || disabled || change.isPending;
  const publicPath = existing ? `${galleryPath}/${existing.id}` : galleryPath;
  return <div className="layout-publication">
    <Button variant="outline" disabled={!source || disabled || locked} aria-expanded={active} onClick={() => {
      if (!open) setScreen(device);
      setOpen(!open);
      setConfirm(false);
      change.reset();
    }}>{active ? "Close sharing" : "Share this layout"}</Button>
    {active && source && <section className="panel stack" aria-label={`Share ${source.name}`}>
      <h3>Share {source.name}</h3>
      <p>{surfaceNames[surface]}. The preview includes the arrangement of cards and blocks.</p>
      <label>Screen <select value={screen} disabled={saving} onChange={(event) => {
        setScreen(event.target.value === "phone" ? "phone" : "computer");
        setConfirm(false);
        change.reset();
      }}>
        <option value="computer">{deviceNames.computer}</option><option value="phone">{deviceNames.phone}</option>
      </select></label>
      {mine.error ? <p role="alert">{mine.error.message}</p> : !mine.data ? <p role="status">Loading sharing settings…</p> : (
        <form className="stack" key={`${source.id}/${screen}/${existing?.revision ?? "new"}`} onSubmit={(event) => {
          event.preventDefault();
          if (saving || confirm) return;
          const fields = new FormData(event.currentTarget);
          const labels = { title: fields.get("title"), author: fields.get("author"), visibility: fields.get("visibility") };
          change.mutate({ url: publicPath, method: existing ? "PUT" : "POST",
            body: existing ? { ...labels, revision: existing.revision } : { ...labels, source: source.id, surface, device: screen } });
        }}>
          <label>Publication title <input name="title" required maxLength={80} disabled={saving}
            defaultValue={existing?.title ?? source.name} /></label>
          <label>Public author name <input name="author" required maxLength={80} disabled={saving}
            defaultValue={existing?.author ?? "Community member"} /></label>
          <label>Visibility <select name="visibility" defaultValue={existing?.visibility ?? "link"} disabled={saving}>
            <option value="link">Anyone with the link</option><option value="public">Public gallery</option>
          </select></label>
          <div className="actions">
            <Button type="submit" disabled={saving || confirm}>{existing ? "Save sharing settings" : "Share layout"}</Button>
            {existing && <>
              <Link to="/layouts/$id" params={{ id: existing.id }}>Open shared layout</Link>
              <Button type="button" variant="outline" disabled={saving} onClick={() => {
                if (!confirm) setConfirm(true);
                else change.mutate({ url: publicPath, method: "DELETE" }, { onSuccess: () => setConfirm(false) });
              }}>{confirm ? "Confirm stop sharing" : "Stop sharing"}</Button>
              {confirm && <Button type="button" variant="outline" onClick={() => setConfirm(false)}>Cancel</Button>}
            </>}
          </div>
          {confirm && <p>The shared link will close and viewers using this layout will return to the preset.</p>}
        </form>
      )}
      {change.error && <div className="actions">
        <p role="alert">{change.error.message}</p>
        <Button variant="outline" onClick={() => { change.reset(); void mine.refetch(); }}>Reload sharing settings</Button>
      </div>}
      {change.isSuccess && <p role="status">Sharing settings saved.</p>}
    </section>}
  </div>;
}
