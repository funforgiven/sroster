import { useQuery } from "@tanstack/react-query";
import { Button } from "./components/ui/button";
import { api, ApiError } from "./lib/api";
import { type Locale, type LocaleSearch, useLocale } from "./lib/locale";

const kinds = ["all", "site", "plugin"] as const;
type Kind = typeof kinds[number];
export type ChangelogSearch = LocaleSearch & { kind?: "site" | "plugin"; page?: number };
type Entry = {
  id: string; kind: Exclude<Kind, "all">; at: string; build: string; changes: string[];
};
type Page = {
  locale: Locale; content_locale: Locale; entries: Entry[];
  page: number; previous_page: number | null; next_page: number | null;
};
const text = {
  en: {
    title: "Changelog", intro: "Changes to the site and phBot plugin development builds.", filter: "Filter by component",
    all: "All", site: "Site", plugin: "Plugin", newer: "Newer", older: "Older", page: "Page", pages: "Changelog pages",
    loading: "Loading changes…", empty: "No changes to show.", missing: "This changelog page is unavailable.", first: "First page",
  },
  tr: {
    title: "Değişiklik geçmişi", intro: "Sitenin ve phBot eklentisinin geliştirme sürümlerindeki değişiklikler.", filter: "Bileşene göre filtrele",
    all: "Tümü", site: "Site", plugin: "Eklenti", newer: "Daha yeni", older: "Daha eski", page: "Sayfa", pages: "Değişiklik sayfaları",
    loading: "Değişiklikler yükleniyor…", empty: "Gösterilecek değişiklik yok.", missing: "Bu değişiklik sayfası kullanılamıyor.", first: "İlk sayfa",
  },
  de: {
    title: "Änderungsprotokoll", intro: "Änderungen an den Entwicklungsversionen der Website und des phBot-Plugins.", filter: "Nach Komponente filtern",
    all: "Alle", site: "Website", plugin: "Plugin", newer: "Neuer", older: "Älter", page: "Seite", pages: "Seiten des Änderungsprotokolls",
    loading: "Änderungen werden geladen…", empty: "Keine Änderungen vorhanden.", missing: "Diese Seite ist nicht verfügbar.", first: "Erste Seite",
  },
  es: {
    title: "Registro de cambios", intro: "Cambios en las versiones de desarrollo del sitio y del complemento de phBot.", filter: "Filtrar por componente",
    all: "Todos", site: "Sitio", plugin: "Complemento", newer: "Más recientes", older: "Más antiguos", page: "Página", pages: "Páginas del registro",
    loading: "Cargando cambios…", empty: "No hay cambios que mostrar.", missing: "Esta página del registro no está disponible.", first: "Primera página",
  },
  "pt-BR": {
    title: "Histórico de alterações", intro: "Alterações nas versões de desenvolvimento do site e do plugin do phBot.", filter: "Filtrar por componente",
    all: "Todas", site: "Site", plugin: "Plugin", newer: "Mais recentes", older: "Mais antigas", page: "Página", pages: "Páginas do histórico",
    loading: "Carregando alterações…", empty: "Nenhuma alteração para mostrar.", missing: "Esta página do histórico não está disponível.", first: "Primeira página",
  },
};

export function Changelog({ search, select }: {
  search: ChangelogSearch; select: (search: ChangelogSearch) => void;
}) {
  const kind = search.kind ?? "all";
  const page = search.page ?? 1;
  const requested = useLocale(search.locale);
  const query = new URLSearchParams({ kind, page: String(page), locale: requested });
  const result = useQuery({
    queryKey: ["changelog", kind, requested, page],
    queryFn: ({ signal }) => api<Page>("/api/public/changelog?" + query, { signal, credentials: "omit" }),
    staleTime: 5 * 60 * 1000,
    placeholderData: (last, previous) => previous?.queryKey[1] === kind && previous?.queryKey[2] === requested
      ? last : undefined,
  });
  const data = result.data;
  const locale = data?.locale ?? requested;
  const labels = text[locale];
  const date = new Intl.DateTimeFormat(locale, { dateStyle: "medium", timeZone: "UTC" });
  const unavailable = result.error instanceof ApiError && result.error.status === 404;
  const pending = result.isPending || result.isPlaceholderData;
  function go(next: number) {
    select({ ...search, page: next === 1 ? undefined : next });
  }
  return <section className="changelog-page" lang={locale}>
    <h1>{labels.title}</h1>
    <p>{labels.intro}</p>
    <fieldset className="changelog-filter actions">
      <legend className="sr-only">{labels.filter}</legend>
      {kinds.map((choice) => <label key={choice}>
        <input className="sr-only" type="radio" name="changelog-kind" checked={kind === choice}
          onChange={() => select({ ...search, kind: choice === "all" ? undefined : choice, page: undefined })} />
        <span>{labels[choice]}</span>
      </label>)}
    </fieldset>
    <div aria-busy={pending}>
      {result.error ? <>
        <p role="alert" lang={unavailable ? locale : "en"}>{unavailable ? labels.missing : result.error.message}</p>
        {unavailable && page > 1 && <Button variant="outline" onClick={() => go(1)}>{labels.first}</Button>}
      </> : !data ? <p role="status">{labels.loading}</p>
        : data.entries.length === 0 ? <p>{labels.empty}</p>
        : <ol className="changelog-entries">
          {data.entries.map((entry) => <li key={entry.id}>
            <article id={entry.id} className="panel changelog-entry">
              <h2>
                <span className="changelog-kind" data-kind={entry.kind}>{labels[entry.kind]}</span>{" "}
                <time dateTime={entry.at}>{date.format(new Date(entry.at.slice(0, 10) + "T00:00:00Z"))}</time>{" "}
                <span className="changelog-build">{entry.build}</span>
              </h2>
              <ul lang={data.content_locale}>
                {entry.changes.map((change) => <li key={change}>{change}</li>)}
              </ul>
            </article>
          </li>)}
        </ol>}
      {data && (data.previous_page !== null || data.next_page !== null) && (
        <nav className="changelog-pagination" aria-label={labels.pages}>
          <Button variant="outline" disabled={pending || data.previous_page === null} focusableWhenDisabled
            onClick={() => { if (data.previous_page !== null) go(data.previous_page); }}>{labels.newer}</Button>
          <span role="status">{labels.page} {data.page.toLocaleString(locale)}</span>
          <Button variant="outline" disabled={pending || data.next_page === null} focusableWhenDisabled
            onClick={() => { if (data.next_page !== null) go(data.next_page); }}>{labels.older}</Button>
        </nav>
      )}
    </div>
  </section>;
}
