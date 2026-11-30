import { Tabs } from "@base-ui/react/tabs";
import { useQuery } from "@tanstack/react-query";
import { Link } from "@tanstack/react-router";
import { ArrowLeft } from "lucide-react";
import { buttonVariants } from "./components/ui/button";
import { api, ApiError } from "./lib/api";
import { type Locale, type LocaleSearch, useLocale } from "./lib/locale";

const copy = {
  en: { news: "News", recent: "Recent news", all: "All news", pictures: "Pictures", picture: "Picture", missing: "This article is unavailable.", loading: "Loading news…", loadingArticle: "Loading article…" },
  tr: { news: "Haberler", recent: "Son haberler", all: "Tüm haberler", pictures: "Görseller", picture: "Görsel", missing: "Bu yazıya ulaşılamıyor.", loading: "Haberler yükleniyor…", loadingArticle: "Yazı yükleniyor…" },
  de: { news: "Neuigkeiten", recent: "Aktuelle Neuigkeiten", all: "Alle Neuigkeiten", pictures: "Bilder", picture: "Bild", missing: "Dieser Artikel ist nicht verfügbar.", loading: "Neuigkeiten werden geladen…", loadingArticle: "Artikel wird geladen…" },
  es: { news: "Noticias", recent: "Noticias recientes", all: "Todas las noticias", pictures: "Imágenes", picture: "Imagen", missing: "Este artículo no está disponible.", loading: "Cargando noticias…", loadingArticle: "Cargando artículo…" },
  "pt-BR": { news: "Notícias", recent: "Notícias recentes", all: "Todas as notícias", pictures: "Imagens", picture: "Imagem", missing: "Este artigo não está disponível.", loading: "Carregando notícias…", loadingArticle: "Carregando artigo…" },
};
type Summary = { slug: string; published: string; locale: Locale; title: string; summary: string };
type Picture = { url: string; alt: string; caption: string; width: number; height: number };
type Article = Summary & { body: string[]; pictures: Picture[] };
type Archive = { locale: Locale; entries: Summary[] };

const newsPath = "/api/public/news";
const querySuffix = (locale?: string) => locale ? "?" + new URLSearchParams({ locale }) : "";

function useNews(locale?: string) {
  return useQuery({
    queryKey: ["news", locale],
    queryFn: ({ signal }) => api<Archive>(newsPath + querySuffix(locale), { signal, credentials: "omit" }),
    staleTime: 5 * 60 * 1000,
  });
}

function DateLabel({ entry }: { entry: Summary }) {
  const date = new Date(entry.published + "T00:00:00Z");
  const formatted = new Intl.DateTimeFormat(entry.locale, { dateStyle: "long", timeZone: "UTC" }).format(date);
  return <time className="news-date" dateTime={entry.published}>{formatted}</time>;
}

function NewsEntries({ entries, search, recent = false }: {
  entries: Summary[]; search: LocaleSearch; recent?: boolean;
}) {
  return <ul className="news-entries">
    {entries.map((entry) => <li key={entry.slug} lang={entry.locale}>
      <article className="news-entry">
        <DateLabel entry={entry} />
        {recent ? <h3><NewsLink entry={entry} search={search} /></h3>
          : <h2><NewsLink entry={entry} search={search} /></h2>}
        <p>{entry.summary}</p>
      </article>
    </li>)}
  </ul>;
}

function NewsLink({ entry, search }: { entry: Summary; search: LocaleSearch }) {
  return <Link to="/news/$slug" params={{ slug: entry.slug }} search={search}>{entry.title}</Link>;
}

export function NewsArchive({ search }: { search: LocaleSearch }) {
  const requested = useLocale(search.locale);
  const result = useNews(requested);
  const locale = result.data?.locale ?? requested;
  return <section className="news-page" lang={locale}>
    <h1>{copy[locale].news}</h1>
    {result.error ? <p role="alert" lang="en">{result.error.message}</p>
      : !result.data ? <p role="status">{copy[locale].loading}</p>
      : <NewsEntries entries={result.data.entries} search={search} />}
  </section>;
}

export function RecentNews() {
  const requested = useLocale();
  const result = useNews(requested);
  if (!result.data?.entries.length) return null;
  const { locale, entries } = result.data;
  return <section className="news-page recent-news" lang={locale} aria-labelledby="recent-news-title">
    <div className="row">
      <h2 id="recent-news-title">{copy[locale].recent}</h2>
      <Link to="/news">{copy[locale].all}</Link>
    </div>
    <NewsEntries entries={entries.slice(0, 3)} search={{}} recent />
  </section>;
}

function Figure({ picture }: { picture: Picture }) {
  return <figure className="news-figure">
    <img src={picture.url} alt={picture.alt} width={picture.width} height={picture.height} decoding="async" />
    <figcaption>{picture.caption}</figcaption>
  </figure>;
}

function NewsPictures({ article }: { article: Article }) {
  if (article.pictures.length < 2) {
    const picture = article.pictures[0];
    return picture ? <Figure picture={picture} /> : null;
  }
  const labels = copy[article.locale];
  return <Tabs.Root defaultValue={0} className="news-pictures">
    <Tabs.List className="actions news-picture-tabs" aria-label={labels.pictures} activateOnFocus>
      {article.pictures.map((picture, index) => (
        <Tabs.Tab key={picture.url} value={index} className={buttonVariants({ variant: "outline" })}
          aria-label={`${labels.picture} ${index + 1}`}>
          {index + 1}
        </Tabs.Tab>
      ))}
    </Tabs.List>
    {article.pictures.map((picture, index) => (
      <Tabs.Panel key={picture.url} value={index} className="news-picture-panel">
        <Figure picture={picture} />
      </Tabs.Panel>
    ))}
  </Tabs.Root>;
}

export function NewsArticle({ slug, search }: { slug: string; search: LocaleSearch }) {
  const requested = useLocale(search.locale);
  const result = useQuery({
    queryKey: ["news", requested, slug],
    queryFn: ({ signal }) => api<Article>(`${newsPath}/${encodeURIComponent(slug)}${querySuffix(requested)}`, {
      signal, credentials: "omit",
    }),
    staleTime: 5 * 60 * 1000,
  });
  const article = result.data;
  const locale = article?.locale ?? requested;
  const labels = copy[locale];
  const unavailable = result.error instanceof ApiError && result.error.status === 404;
  return <section className="news-page news-detail" lang={locale}>
    <Link to="/news" search={search} className="news-back"><ArrowLeft size={16} aria-hidden="true" />{labels.all}</Link>
    {result.error ? <h1 lang={unavailable ? locale : "en"}>{unavailable
      ? labels.missing : result.error.message}</h1>
      : !article ? <p role="status">{labels.loadingArticle}</p>
      : <article>
        <DateLabel entry={article} />
        <h1>{article.title}</h1>
        <p className="news-lead">{article.summary}</p>
        <NewsPictures key={slug} article={article} />
        <div className="news-body">
          {article.body.map((paragraph) => <p key={paragraph}>{paragraph}</p>)}
        </div>
      </article>}
  </section>;
}
