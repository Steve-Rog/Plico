import type { FC, ReactNode } from "react";

interface HighlightProps {
  /**
   * The plain text to render.
   */
  text: string;
  /**
   * Search keyword; empty / only spaces renders the text as is.
   * Same matching as the Rust backend: case-insensitive substring, no regex / tokens.
   */
  keyword?: string;
  /**
   * Class name for the outer `<span>` (it does not affect layout, only an optional style wrapper).
   */
  className?: string;
}

const APP_FILTER_TOKEN = /(^|\s)app:("[^"]*"|\S*)/gi;

/**
 * Wraps the substrings of `text` that match `keyword` in `<mark>`, matching like the backend SQL
 * `LIKE '%kw%'` / FTS5 trigram (case-insensitive, split by Unicode code units).
 *
 * A pure display component: it reads no store, the caller passes keyword, so it can be reused
 * outside the shelf. An empty keyword takes the fast path and returns the text as is, no
 * allocation.
 */
const Highlight: FC<HighlightProps> = (props) => {
  const { text, keyword, className } = props;

  // `app:name` / `app:"name"` are filters handled by Rust, not text to highlight. Whitespace is
  // only collapsed when a token was removed, mirroring the Rust side (otherwise text is untouched).
  const raw = keyword ?? "";
  const withoutFilters = raw.replace(APP_FILTER_TOKEN, " ");
  const kw = (
    withoutFilters === raw ? raw : withoutFilters.replace(/\s+/g, " ")
  ).trim();

  if (!kw) return <span className={className}>{text}</span>;

  const lowerText = text.toLowerCase();
  const lowerKw = kw.toLowerCase();
  const kwLen = lowerKw.length;

  const nodes: ReactNode[] = [];
  let cursor = 0;
  let matchIndex = lowerText.indexOf(lowerKw);
  let key = 0;

  while (matchIndex !== -1) {
    if (matchIndex > cursor) {
      nodes.push(text.slice(cursor, matchIndex));
    }

    nodes.push(
      <mark className="bg-ant-gold-3" key={key++}>
        {text.slice(matchIndex, matchIndex + kwLen)}
      </mark>,
    );

    cursor = matchIndex + kwLen;
    matchIndex = lowerText.indexOf(lowerKw, cursor);
  }

  if (cursor < text.length) {
    nodes.push(text.slice(cursor));
  }

  return <span className={className}>{nodes}</span>;
};

export default Highlight;
