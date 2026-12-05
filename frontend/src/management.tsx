import { lazy, Suspense, useEffect, useRef, useState, type ComponentProps, type FormEvent } from "react";
const Admissions = lazy(() => import("./admissions"));
const ReceivedGrants = lazy(() => import("./received-grants"));
const PictureLinks = lazy(() =>
  import("./picture-links").then(({ PictureLinks }) => ({
    default: PictureLinks,
  })),
);
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Dialog } from "@base-ui/react/dialog";
import { Button } from "./components/ui/button";
import { readableQueryData, api, ApiError, post } from "./lib/api";
import {
  grantAccessLabel, grantPermissionSummary, grantPresets, permissionChoices, permissionCopy, presetChoices, presetCopy,
  type GrantPermission, type GrantPreset,
} from "./lib/grant-permissions";
import { installationCopy, installationStatusCopy, type InstallationStatus } from "./lib/installation-copy";
import { useLiveView } from "./lib/live-views";
import { copyFor, relativeAge, useCopy, useLocale, type Locale } from "./lib/locale";
import { isPublicSection, publicLinkCopy, publicSectionCopy, publicSectionHelp, type PublicSection } from "./lib/public-character-copy";
import { durationCopy, grantDurations, presetHelp, sharingCopy } from "./lib/sharing-copy";
import { useParty } from "./lib/party";
import { Link } from "@tanstack/react-router";
import { useSession } from "./lib/session";
import { RequestErrorText } from "./request-error-text";
import { CharacterListGroups, GroupedCharacterChoices } from "./roster-character-choices";
export { SharedCharacter } from "./shared-character";

type Installation = {
  id: number;
  name: string;
  created_at: number;
  revoked_at: number | null;
  status?: InstallationStatus;
  rotation_expires: number | null;
  rotation_id?: string | null;
  rotated_at: number | null;
};
type PublicLink = {
  id: number;
  label: string;
  sections: string[];
  revoked_at: number | null;
};
type Target = {
  id: number;
  name?: string;
  server: string;
  characters?: string[];
};
type Grant = {
  id: number;
  recipient: string;
  scope: "account" | "character" | "all_accounts";
  target: number | null;
  access: "read" | "play";
  permissions?: GrantPermission[];
  expires_at: number | null;
  expired: boolean;
};
type GrantSettings = {
  accounts: Target[];
  characters: Target[];
  grants: Grant[];
};

function useWrite<T>(path: string, csrf: string, refresh: readonly unknown[], gcTime?: number) {
  const queries = useQueryClient();
  return useMutation({
    mutationFn: (body: unknown) => post<T>(path, csrf, body),
    onSuccess: () => queries.invalidateQueries({ queryKey: refresh }),
    gcTime,
  });
}
function Revoke({
  path,
  csrf,
  refresh,
  label,
  disabled,
}: {
  path: string;
  csrf: string;
  refresh: readonly unknown[];
  label: string;
  disabled?: boolean;
}) {
  const mutation = useWrite<void>(path, csrf, refresh);
  return (
    <div>
      <Button
        variant="outline"
        disabled={disabled || mutation.isPending}
        onClick={() => mutation.mutate({})}
      >
        {label}
      </Button>
      {mutation.error && <p role="alert"><RequestErrorText error={mutation.error} /></p>}
    </div>
  );
}

function IssuedInstallationCredential({ token, hide }: { token: string; hide: () => void }) {
  const t = useCopy(installationCopy);
  const field = useRef<HTMLInputElement>(null);
  const [status, setStatus] = useState<"copied" | "copyManually" | null>(null);
  async function copy() {
    try {
      await navigator.clipboard.writeText(token);
      setStatus("copied");
    } catch {
      field.current?.focus();
      field.current?.select();
      setStatus("copyManually");
    }
  }
  return <div className="stack">
    <input ref={field} value={token} aria-label={t("credential")} className="secret" readOnly
      autoComplete="off" spellCheck={false} onFocus={(event) => event.currentTarget.select()} />
    <div className="actions">
      <Button size="sm" variant="outline" onClick={copy}>{t("copy")}</Button>
      <Button size="sm" variant="outline" onClick={hide}>{t("hide")}</Button>
    </div>
    {status && <p role="status">{t(status)}</p>}
  </div>;
}

function InstallationRow({
  installation,
  csrf,
  canWrite,
  refresh,
  now,
}: {
  installation: Installation;
  csrf: string;
  canWrite: boolean;
  refresh: readonly unknown[];
  now: number;
}) {
  const locale = useLocale();
  const t = useCopy(installationCopy);
  const statusLabel = useCopy(installationStatusCopy);
  const client = useQueryClient();
  const path = `/api/installations/${installation.id}/rotation`;
  const issue = useWrite<{ token: string; expires: number; rotation_id?: string }>(path, csrf, refresh, 0);
  const pending = issue.data?.expires === installation.rotation_expires
    && issue.data?.rotation_id === installation.rotation_id ? issue.data : undefined;
  const cancel = useMutation({
    mutationFn: (rotationId: string | null | undefined) =>
      api(rotationId ? path + "?" + new URLSearchParams({ rotation_id: rotationId }) : path,
        { method: "DELETE", headers: { "X-CSRF-Token": csrf } }),
    onSuccess: async () => {
      issue.reset();
      await client.invalidateQueries({ queryKey: refresh });
    },
    onError: (error) => {
      if (error instanceof ApiError && (error.status === 409 || error.status === 404)) {
        return client.invalidateQueries({ queryKey: refresh });
      }
    },
  });
  const status = installation.revoked_at !== null ? "revoked" : installation.status ?? "unavailable";
  const rotationPending = installation.rotation_expires !== null && installation.rotation_expires > now;
  const created = new Date(installation.created_at * 1000);
  return (
    <div className="installation-item">
      <div className="list-row">
        <div>
          <div className="actions">
            <strong>{installation.name}</strong>
            <span className="badge"
              data-tone={status === "revoked" ? "danger" : status === "reporting" ? "ok" : "warn"} data-dot>
              {statusLabel(status)}
            </span>
          </div>
          <small>
            <time dateTime={created.toISOString()} title={created.toLocaleString(locale)}>
              {t("created", { time: relativeAge(installation.created_at, now, locale) })}
            </time>
            {!rotationPending && installation.rotated_at != null && (
              <>{" · "}{t("rotated", { time: new Date(installation.rotated_at * 1000).toLocaleString(locale) })}</>
            )}
          </small>
        </div>
        {installation.revoked_at === null && (
          <div className="actions">
            {rotationPending ? (
              <Button
                variant="outline"
                disabled={!canWrite || cancel.isPending}
                onClick={() => cancel.mutate(installation.rotation_id)}
              >
                {t("cancelRotation")}
              </Button>
            ) : (
              <Button
                variant="outline"
                disabled={!canWrite || issue.isPending}
                onClick={() => issue.mutate({})}
              >
                {t("rotate")}
              </Button>
            )}
            <Revoke
              path={`/api/installations/${installation.id}/revoke`}
              csrf={csrf}
              refresh={refresh}
              disabled={!canWrite}
              label={t("revoke")}
            />
          </div>
        )}
      </div>
      {installation.revoked_at === null && rotationPending && (
        <div className="installation-pending">
          <p>
            {t("pending", { time: new Date(installation.rotation_expires! * 1000).toLocaleTimeString(locale) })}
          </p>
          {canWrite && pending &&
            <IssuedInstallationCredential key={pending.rotation_id ?? pending.expires} token={pending.token} hide={issue.reset} />}
        </div>
      )}
      {(issue.error || cancel.error) && (
        <p role="alert"><RequestErrorText error={(issue.error || cancel.error)} /></p>
      )}
    </div>
  );
}

export function Installations({ csrf }: { csrf: string }) {
  const session = useSession();
  const scope = session.data?.cache_scope ?? null;
  const canWrite = !!scope && !!csrf && !session.data?.user?.locked;
  return <InstallationSettings key={scope ?? "pending"} csrf={csrf} scope={scope} canWrite={canWrite} />;
}

function InstallationSettings({ csrf, scope, canWrite }: {
  csrf: string; scope: string | null; canWrite: boolean;
}) {
  const locale = useLocale();
  const t = useCopy(installationCopy);
  const key = ["installations", scope];
  const live = useLiveView({ topic: "installations" }, key, scope !== null);
  const list = useQuery({
    queryKey: key,
    enabled: scope !== null,
    queryFn: ({ signal }) => api<{ installations: Installation[]; now?: number }>("/api/installations", { signal }),
    refetchInterval: (query) => live ? false
      : query.state.data?.installations.some((row) => row.rotation_expires !== null) ? 3000 : 10000,
    refetchOnWindowFocus: !live,
    refetchIntervalInBackground: true,
  });
  const [clock, setClock] = useState(Date.now);
  useEffect(() => {
    const timer = window.setInterval(() => setClock(Date.now()), 1000);
    return () => window.clearInterval(timer);
  }, []);
  const roster = useParty();
  const ownedCharacters = readableQueryData(roster)?.members.filter((character) => character.access === "owner") ?? [];
  const issue = useWrite<{ id: number; token: string }>(
    "/api/installations",
    csrf,
    key,
    0,
  );
  function create(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    if (!canWrite || issue.isPending) return;
    const form = e.currentTarget;
    issue.mutate(
      { name: new FormData(form).get("name") },
      { onSuccess: () => form.reset() },
    );
  }
  const data = readableQueryData(list);
  const installations = data?.installations ?? [];
  const showCredential = canWrite && issue.data && installations.some((installation) =>
    installation.id === issue.data?.id && installation.revoked_at === null && installation.rotated_at == null);
  const elapsed = Math.max(0, Math.floor((clock - list.dataUpdatedAt) / 1000));
  const now = data?.now === undefined ? Math.floor(clock / 1000) : data.now + elapsed;
  return (
    <>
      <div className="page-header" lang={locale}>
        <div>
          <h1>{t("title")}</h1>
          <p>{t("intro")}</p>
        </div>
      </div>
      <div className="workspace-main-side">
        <div className="stack">
          <section className="panel" lang={locale}>
            <div className="row">
              <h2>{t("pcList")}</h2>
              <span className="badge">{installations.length.toLocaleString(locale)}</span>
            </div>
            {!data && list.isError ? (
              <p role="alert"><RequestErrorText error={list.error} /></p>
            ) : list.isPending ? (
              <p role="status">{t("loading")}</p>
            ) : installations.length === 0 ? (
              <p>{t("empty")}</p>
            ) : (
              <div className="divided-list">
                {installations.map((installation) => (
                  <InstallationRow
                    key={installation.id}
                    installation={installation}
                    csrf={csrf}
                    canWrite={canWrite}
                    refresh={key}
                    now={now}
                  />
                ))}
              </div>
            )}
          </section>
          <div id="new-characters">
            <Suspense fallback={<p role="status">{t("loadingAdmissions")}</p>}>
              <Admissions csrf={csrf} />
            </Suspense>
          </div>
        </div>
        <div className="stack">
          <section className="panel" lang={locale}>
            <h2>{t("connect")}</h2>
            <p>{t("setup")}</p>
            <p>{t("enrollmentData")}</p>
            <form className="stack" onSubmit={create}>
              <label>
                {t("pcName")} <input type="text" name="name" required maxLength={100} disabled={!canWrite} />
              </label>
              <Button type="submit" disabled={!canWrite || issue.isPending}>
                {t("create")}
              </Button>
            </form>
            {issue.error && <p role="alert"><RequestErrorText error={issue.error} /></p>}
            {showCredential && issue.data && (
              <div className="stack">
                <p>{t("saveCredential")}</p>
                <IssuedInstallationCredential key={issue.data.id} token={issue.data.token} hide={issue.reset} />
              </div>
            )}
          </section>
          <section className="panel" id="chat-keys" aria-labelledby="chat-key-heading">
            <h2 id="chat-key-heading">{t("chatKeys")}</h2>
            {ownedCharacters.length ? (
              <CharacterListGroups characters={ownedCharacters} className="divided-list" render={(character) => (
                <li>
                  <Link to="/characters/$id" params={{ id: String(character.id) }} hash="game-chat">
                    {character.server} · {character.name}
                  </Link>
                </li>
              )} />
            ) : <p>{t("chatKeysWaiting")}</p>}
          </section>
        </div>
      </div>
    </>
  );
}

function PublicSectionChoice({ section, ...input }: { section: PublicSection } & ComponentProps<"input">) {
  const label = useCopy(publicSectionCopy);
  const help = useCopy(publicSectionHelp);
  return (
    <label className="checkbox-option">
      <input {...input} type="checkbox" />
      <span>{label(section)}<small className="block muted">{help(section)}</small></span>
    </label>
  );
}

function LinkSections({
  link,
  sections,
  csrf,
  refresh,
}: {
  link: PublicLink;
  sections: PublicSection[];
  csrf: string;
  refresh: string[];
}) {
  const t = useCopy(publicLinkCopy);
  const client = useQueryClient();
  const session = useSession();
  const update = useMutation({
    mutationFn: ({
      section,
      included,
    }: {
      section: PublicSection;
      included: boolean;
    }) =>
      api<void>(`/api/links/${link.id}/sections/${section}`, {
        method: "PUT",
        headers: { "Content-Type": "application/json", "X-CSRF-Token": csrf },
        body: JSON.stringify({ included }),
      }),
    onSettled: () => client.invalidateQueries({ queryKey: refresh }),
  });
  return (
    <details>
      <summary>{t("edit")}</summary>
      <fieldset
        disabled={update.isPending || !csrf || !!session.data?.user?.locked}
      >
        <legend>{t("visibleThrough", { label: link.label })}</legend>
        {sections.map((section) => (
          <PublicSectionChoice
            key={section}
            section={section}
            checked={link.sections.includes(section)}
            onChange={(event) => update.mutate({ section, included: event.target.checked })}
          />
        ))}
      </fieldset>
      {update.error && <p role="alert"><RequestErrorText error={update.error} /></p>}
    </details>
  );
}

function IssuedCharacterLink({ url, hide }: { url: string; hide: () => void }) {
  const t = useCopy(publicLinkCopy);
  const address = useRef<HTMLInputElement>(null);
  const [message, setMessage] = useState<"copySuccess" | "copyManually" | null>(null);

  async function copyLink() {
    try {
      await navigator.clipboard.writeText(url);
      setMessage("copySuccess");
    } catch {
      address.current?.focus();
      address.current?.select();
      setMessage("copyManually");
    }
  }

  return (
    <div className="stack">
      <p>{t("created")}</p>
      <input
        ref={address}
        aria-label={t("address")}
        className="secret"
        value={url}
        readOnly
        autoComplete="off"
        spellCheck={false}
        onFocus={(event) => event.currentTarget.select()}
      />
      <div className="actions">
        <Button type="button" variant="outline" onClick={copyLink}>{t("copy")}</Button>
        <a target="_blank" rel="noreferrer" href={url}>{t("open")}</a>
        <Button type="button" variant="outline" onClick={hide}>{t("hide")}</Button>
      </div>
      {message && <p role="status">{t(message)}</p>}
    </div>
  );
}

export function CharacterLinks({ id, csrf }: { id: string; csrf: string }) {
  const locale = useLocale();
  const t = useCopy(publicLinkCopy);
  const sectionLabel = useCopy(publicSectionCopy);
  const session = useSession();
  const client = useQueryClient();
  const canWrite = !!csrf && !session.data?.user?.locked;
  const scope = session.data?.cache_scope;
  const key = ["links", id, scope ?? ""];
  const path = `/api/characters/${encodeURIComponent(id)}/links`;
  const live = useLiveView({ topic: "public_links", character: Number(id) }, key, !!scope);
  const list = useQuery({
    meta: { characterAccess: true },
    queryKey: key,
    enabled: !!scope,
    queryFn: ({ signal }) =>
      api<{ links: PublicLink[]; available_sections: string[] }>(path, { signal }),
    refetchInterval: live ? false : 10000,
    refetchOnWindowFocus: !live,
  });
  const data = readableQueryData(list);
  const available = data?.available_sections.filter(isPublicSection) ?? [];
  const issue = useMutation({
    gcTime: 0,
    mutationFn: (body: { label: string; sections: PublicSection[] }) =>
      post<{ id: number; url: string }>(path, csrf, body),
    onSuccess: () => client.invalidateQueries({ queryKey: key }),
  });
  function create(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    if (!canWrite || issue.isPending || !list.data || list.isError) return;
    const form = e.currentTarget;
    const data = new FormData(form);
    const selected = data.getAll("sections");
    issue.mutate(
      { label: String(data.get("label") ?? ""), sections: available.filter((section) => selected.includes(section)) },
      { onSuccess: () => form.reset() },
    );
  }
  const { data: issued, reset: hideIssued } = issue;
  const issuedLink = data?.links.find((link) => link.id === issued?.id);
  const revoked = issuedLink?.revoked_at != null;
  const accessLost = list.error instanceof ApiError && list.error.status === 404;
  useEffect(() => {
    if (issued && (revoked || accessLost)) hideIssued();
  }, [accessLost, hideIssued, issued, revoked]);
  return (
    <section className="panel" lang={locale}>
      <h2>{t("title")}</h2>
      <Suspense fallback={null}>
        <PictureLinks character={id} csrf={csrf} />
      </Suspense>
      {!data && list.error && <p role="alert"><RequestErrorText error={list.error} /></p>}
      {!!data?.links.length && (
        <div className="divided-list">
          {data.links.map((l) => (
            <div key={l.id} className="list-row">
              <p>
                <strong>{l.label}</strong>{" · "}
                {new Intl.ListFormat(locale).format([t("profile"), ...l.sections.filter(isPublicSection).map((section) => sectionLabel(section))])}
                {l.revoked_at !== null && ` · ${t("revoked")}`}
              </p>
              {l.revoked_at === null && (
                <div className="actions">
                  <LinkSections
                    link={l}
                    sections={available}
                    csrf={csrf}
                    refresh={key}
                  />
                  <Revoke
                    path={`/api/links/${l.id}/revoke`}
                    csrf={csrf}
                    refresh={key}
                    label={t("revoke")}
                    disabled={!canWrite}
                  />
                </div>
              )}
            </div>
          ))}
        </div>
      )}
      <form onSubmit={create} className="stack">
        <label>
          {t("label")} <input name="label" type="text" required maxLength={80} />
        </label>
        <fieldset>
          <legend>{t("include")}</legend>
          <p>{t("profileHelp")}</p>
          <div className="public-link-sections">
            {available.map((section) => (
              <PublicSectionChoice key={section} section={section} name="sections" value={section} />
            ))}
          </div>
        </fieldset>
        <Button type="submit" disabled={!canWrite || issue.isPending || !list.data || list.isError}>
          {t("create")}
        </Button>
      </form>
      {issue.error && <p role="alert"><RequestErrorText error={issue.error} /></p>}
      {issued && canWrite && issuedLink?.revoked_at === null
        && <IssuedCharacterLink key={issued.id} url={issued.url} hide={hideIssued} />}
    </section>
  );
}

function targetName(target: Target, locale: Locale) {
  const name = target.name ?? (target.characters?.join(", ")
    || copyFor(sharingCopy, locale)("emptyAccount", { id: String(target.id) }));
  return `${target.server} · ${name}`;
}

type GrantPayload = {
  scope: Grant["scope"];
  access: Grant["access"];
  permissions?: GrantPermission[];
  targets: number[];
  friend_code?: string;
  recipient_review?: string;
  duration_seconds?: number | null;
  confirm_all_accounts?: boolean;
};

export function GrantForm({
  scope,
  targets,
  csrf,
  fromRoster = false,
}: {
  scope: Grant["scope"];
  targets: Target[];
  csrf: string;
  fromRoster?: boolean;
}) {
  const t = useCopy(sharingCopy);
  const permissionLabel = useCopy(permissionCopy);
  const presetLabel = useCopy(presetCopy);
  const presetDescription = useCopy(presetHelp);
  const durationLabel = useCopy(durationCopy);
  const locale = useLocale();
  const session = useSession();
  const canShare = !!csrf && !session.data?.user?.locked;
  const save = useWrite<void>("/api/grants", csrf, ["grants"]);
  const [message, setMessage] = useState<"saved" | "unavailableReview" | "chooseTargets" | null>(null);
  const [address, setAddress] = useState("");
  const [selectedTargets, setSelectedTargets] = useState<number[]>([]);
  const reviewButton = useRef<HTMLButtonElement>(null);
  const [preset, setPreset] = useState<GrantPreset>("read");
  const [custom, setCustom] = useState<GrantPermission[]>([]);
  const permissions = preset === "custom" ? custom : grantPresets[preset];
  const allAccounts = scope === "all_accounts";
  const [review, setReview] = useState<{
    recipient: string;
    payload: GrantPayload;
    form: HTMLFormElement;
    duration: (typeof grantDurations)[number];
    preset: GrantPreset;
    targets: Target[];
  } | null>(null);
  const lookup = useMutation({
    mutationFn: (selector: { friend_code: string } | { email: string }) =>
      post<{ recipient: string; recipient_review?: string }>("/api/grants/recipient", csrf, selector),
  });

  function saveAccess(payload: GrantPayload, form: HTMLFormElement) {
    save.mutate(payload, {
      onSuccess: () => {
        form.reset();
        setSelectedTargets([]);
        setAddress("");
        setPreset("read");
        setCustom([]);
        setReview(null);
        setMessage("saved");
      },
    });
  }

  function submit(e: FormEvent<HTMLFormElement>) {
    e.preventDefault();
    const recipientInput = address.trim();
    if (!canShare || !recipientInput || lookup.isPending || save.isPending
      || (preset === "custom" && permissions.length === 0)) return;
    const form = e.currentTarget;
    const fields = new FormData(form);
    const duration = grantDurations.find((value) => value === fields.get("duration")) ?? "keep";
    const byEmail = recipientInput.includes("@");
    setMessage(null);
    save.reset();
    lookup.reset();
    const selected = new Set(fields.getAll("targets").map(Number));
    const reviewedTargets = allAccounts ? [] : targets.filter((target) => fromRoster || selected.has(target.id));
    if (!allAccounts && (reviewedTargets.length === 0 || reviewedTargets.length > 100)) {
      setMessage("chooseTargets");
      return;
    }
    const payload: GrantPayload = {
      scope,
      access: preset === "play" ? "play" : "read",
      permissions,
      targets: reviewedTargets.map((target) => target.id),
      ...(byEmail ? {} : { friend_code: recipientInput }),
      ...(duration === "keep"
        ? {}
        : { duration_seconds: duration ? Number(duration) : null }),
    };
    lookup.mutate(byEmail ? { email: recipientInput } : { friend_code: recipientInput }, {
      onSuccess: ({ recipient, recipient_review }) => {
        if (byEmail && !recipient_review) {
          setMessage("unavailableReview");
          return;
        }
        setReview({
          recipient, form, duration, preset, targets: reviewedTargets,
          payload: byEmail ? { ...payload, recipient_review } : payload,
        });
      },
    });
  }
  const heading = allAccounts ? t("shareAll") : scope === "account" ? t("shareAccounts")
    : fromRoster && targets.length === 1 && targets[0].name
      ? t("shareWith", { name: targets[0].name })
      : t("shareCharacters");
  const fixedSelectionChanged = review && fromRoster
    && (targets.length !== review.targets.length || targets.some((target) => !review.payload.targets.includes(target.id)));
  const reviewOutdated = save.error instanceof ApiError && [404, 409].includes(save.error.status);
  function targetChoice(target: Target) {
    return <label key={target.id} className="checkbox-option">
      <input type="checkbox" name="targets" value={target.id} checked={selectedTargets.includes(target.id)}
        onChange={(event) => {
          const checked = event.currentTarget.checked;
          setSelectedTargets((current) => checked ? [...current, target.id] : current.filter((id) => id !== target.id));
        }} />
      {targetName(target, locale)}
    </label>;
  }
  return (
    <section className="panel">
      <h2>{heading}</h2>
      {scope === "account" && <p>{t("accountHelp")}</p>}
      {allAccounts && <p>{t("allAccountsHelp")}</p>}
      <form className="stack" onSubmit={submit}>
        {allAccounts ? null : fromRoster ? (
          <ul aria-label={t("selectedCharacters")}>
            {targets.map((target) => (
              <li key={target.id}>{targetName(target, locale)}</li>
            ))}
          </ul>
        ) : (
          <fieldset>
            <legend>{t(scope === "account" ? "accounts" : "characters")}</legend>
            {scope === "character" ? <GroupedCharacterChoices characters={targets} render={targetChoice} /> : targets.map(targetChoice)}
          </fieldset>
        )}
        <label>
          {t("recipient")}{" "}
          <input
            type="text"
            name="recipient"
            value={address}
            onChange={(event) => setAddress(event.target.value)}
            autoComplete="off"
            spellCheck={false}
            required
            maxLength={254}
          />
        </label>
        <label>
          {t("access")}{" "}
          <select name="access" value={preset} onChange={(event) => setPreset(event.target.value as GrantPreset)}>
            {presetChoices.map((key) => <option key={key} value={key}>{presetLabel(key)}</option>)}
          </select>
        </label>
        <p className="muted">{presetDescription(preset)}</p>
        {preset === "custom" ? <fieldset>
          <legend>{t("permissions")}</legend>
          {permissionChoices.map((key) => <label key={key} className="checkbox-option">
            <input type="checkbox" checked={custom.includes(key)} onChange={(event) => {
              const checked = event.target.checked;
              setCustom((previous) => checked ? [...previous, key] : previous.filter((permission) => permission !== key));
            }} />
            {permissionLabel(key)}
          </label>)}
        </fieldset> : permissions.length > 0 && <p className="muted">{grantPermissionSummary(locale, permissions)}</p>}
        <label>
          {t("duration")}
          <select name="duration" defaultValue="keep">
            {grantDurations.map((value) => <option key={value} value={value}>{durationLabel(value)}</option>)}
          </select>
        </label>
        <Button
          ref={reviewButton}
          type="submit"
          disabled={!canShare || !address.trim() || save.isPending || lookup.isPending || (preset === "custom" && permissions.length === 0)}
        >
          {t(allAccounts ? "reviewAll" : "review")}
        </Button>
      </form>
      {lookup.error && <p role="alert">{lookup.error instanceof ApiError && lookup.error.status === 404
        ? t("recipientUnavailable") : <RequestErrorText error={lookup.error} />}</p>}
      {message && <p role={message === "saved" ? "status" : "alert"}>{t(message)}</p>}
      <Dialog.Root
        open={!!review}
        onOpenChange={(open) => {
          if (!open && !save.isPending) {
            setReview(null);
            save.reset();
          }
        }}
      >
        <Dialog.Portal>
          <Dialog.Backdrop className="pin-backdrop" />
          <Dialog.Popup className="panel pin-dialog" finalFocus={reviewButton}>
            <Dialog.Title>{t(allAccounts ? "confirmAllTitle" : "confirmTitle")}</Dialog.Title>
            {review && (
              <>
                <Dialog.Description>
                  {t(allAccounts ? "reviewAllAccounts" : scope === "account" ? "reviewAccount" : "reviewCharacter",
                    { recipient: review.recipient })}
                </Dialog.Description>
                {!!review.targets.length && <ul>{review.targets.map((target) => <li key={target.id}>{targetName(target, locale)}</li>)}</ul>}
                <p>{grantAccessLabel(locale, review.payload.access, review.payload.permissions)} · {durationLabel(review.duration)}</p>
                <p>{review.payload.permissions?.length
                  ? grantPermissionSummary(locale, review.payload.permissions)
                  : presetDescription(review.preset)}</p>
                {fixedSelectionChanged && <p role="alert">{t("selectionChanged")}</p>}
                {save.error && <p role="alert">{reviewOutdated ? t("reviewAgain") : <RequestErrorText error={save.error} />}</p>}
                <div className="actions">
                  <Dialog.Close render={<Button variant="outline" disabled={save.isPending} />}>
                    {t("cancel")}
                  </Dialog.Close>
                  <Button
                    disabled={!canShare || save.isPending || !!fixedSelectionChanged || reviewOutdated}
                    onClick={() => saveAccess(
                      allAccounts ? { ...review.payload, confirm_all_accounts: true } : review.payload,
                      review.form,
                    )}
                  >
                    {t(allAccounts ? "confirmAll" : "confirm")}
                  </Button>
                </div>
              </>
            )}
          </Dialog.Popup>
        </Dialog.Portal>
      </Dialog.Root>
    </section>
  );
}

export function Friends({
  csrf,
  friendCode,
}: {
  csrf: string;
  friendCode: string;
}) {
  const t = useCopy(sharingCopy);
  const locale = useLocale();
  const client = useQueryClient();
  const session = useSession();
  const [copyStatus, setCopyStatus] = useState<"codeCopied" | "copyManually" | null>(null);
  const replaceCode = useMutation({
    mutationFn: (expected: string) =>
      post<void>("/api/account/friend-code", csrf, { expected }),
    onMutate: () => setCopyStatus(null),
    onSettled: () => client.invalidateQueries({ queryKey: ["session"] }),
  });
  const key = ["grants"];
  const live = useLiveView({ topic: "grants_given" }, key, true);
  const query = useQuery({
    queryKey: key,
    queryFn: ({ signal }) => api<GrantSettings>("/api/grants", { signal }),
    refetchInterval: (q) => {
      if (live) return false;
      const now = Date.now();
      const delay = q.state.data?.grants.reduce(
        (ms, g) => g.expires_at === null || g.expired ? ms : Math.min(ms, g.expires_at * 1000 - now),
        10000,
      );
      return Math.max(1000, delay ?? 10000);
    },
  });
  const settings = readableQueryData(query);
  return (
    <>
      <div className="page-header">
        <div>
          <h1>{t("title")}</h1>
          <p>{t("intro")}</p>
        </div>
      </div>
      <div className="columns">
        <section className="panel">
          <h2>{t("friendCode")}</h2>
          <p>{t("codeHelp")}</p>
          <code className="secret">{friendCode}</code>
          <div className="actions">
            <Button
              variant="outline"
              onClick={async () => {
                try {
                  await navigator.clipboard.writeText(friendCode);
                  setCopyStatus("codeCopied");
                } catch {
                  setCopyStatus("copyManually");
                }
              }}
            >
              {t("copyCode")}
            </Button>
            <Button
              variant="outline"
              disabled={
                !csrf || !!session.data?.user?.locked || replaceCode.isPending
              }
              onClick={() => replaceCode.mutate(friendCode)}
            >
              {t("newCode")}
            </Button>
          </div>
          <p>{t("rotateHelp")}</p>
          {copyStatus && <p role="status">{t(copyStatus)}</p>}
          {replaceCode.isSuccess && <p role="status">{t("newCodeReady")}</p>}
          {replaceCode.error && <p role="alert"><RequestErrorText error={replaceCode.error} /></p>}
        </section>
        <Suspense fallback={<p role="status">{t("loadingReceived")}</p>}>
          <ReceivedGrants />
        </Suspense>
      </div>
      {!settings && query.error && <p role="alert"><RequestErrorText error={query.error} /></p>}
      {!!settings?.grants.length && (
        <section className="panel">
          <h2>{t("granted")}</h2>
          <div className="divided-list">
            {settings.grants.map((g) => {
              const target = (
                g.scope === "account" ? settings.accounts : settings.characters
              ).find((t) => t.id === g.target);
              return (
                <div className="row" key={g.id}>
                  <p>
                    <strong>{g.recipient}</strong> ·{" "}
                    {grantAccessLabel(locale, g.access, g.permissions)}
                    {!!g.permissions?.length && <><br /><small>{grantPermissionSummary(locale, g.permissions)}</small></>}
                    <br />
                    {g.scope === "all_accounts"
                      ? t("allAccounts")
                      : target && targetName(target, locale)}
                    {g.expires_at != null && (
                      <>
                        <br />
                        <small>
                          {t(g.expired ? "expired" : "expires", { time: new Date(g.expires_at * 1000).toLocaleString(locale) })}
                        </small>
                      </>
                    )}
                  </p>
                  <Revoke
                    path={`/api/grants/${g.id}/revoke`}
                    csrf={csrf}
                    refresh={key}
                    label={t("revoke")}
                  />
                </div>
              );
            })}
          </div>
        </section>
      )}
      {settings && (
        <div className="columns">
          {!!settings.characters.length && (
            <GrantForm
              scope="character"
              targets={settings.characters}
              csrf={csrf}
            />
          )}
          {!!settings.accounts.length && (
            <GrantForm
              scope="account"
              targets={settings.accounts}
              csrf={csrf}
            />
          )}
          <GrantForm scope="all_accounts" targets={[]} csrf={csrf} />
        </div>
      )}
    </>
  );
}
