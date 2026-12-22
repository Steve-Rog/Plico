import type { ClipboardItem } from "@/types/clipboard";

const MAX_TICKET_CHARS = 140;
/** `SK-2342`: a project key in capitals and a number, as Jira and Linear write them. */
const TICKET_CODE = /^([A-Z][A-Z\d]{1,9})-([1-9]\d{0,5})$/;
/** The code followed by its title: `SK-2342 Fix login`, `SK-2342: fix login`, `[SK-2342] …`. */
const TICKET_TITLE =
  /^\[?([A-Z][A-Z\d]{1,9})-([1-9]\d{0,5})(?:\]:?|:)?\s+(?:[-–—|·]\s+)?(\S.*)$/;
/** A branch named after the ticket: `feature/SK-2342-fix-login`. */
const TICKET_BRANCH =
  /^(?:[\w.-]+\/)*([A-Z][A-Z\d]{1,9})-([1-9]\d{0,5})(?:[-_][A-Za-z][\w./-]*)?$/;
/** Standards and names written like a ticket (`UTF-8`, `SHA-256`, `COVID-19`). */
const NOT_PROJECTS = new Set([
  "AES",
  "COVID",
  "CVE",
  "GPT",
  "HTTP",
  "IEC",
  "IEEE",
  "ISO",
  "MD",
  "RFC",
  "RSA",
  "SARS",
  "SHA",
  "UCS",
  "UTF",
]);

export interface Ticket {
  number: string;
  project: string;
  /** The ticket's title or the whole branch name; null for a code on its own. */
  detail: string | null;
  isBranch: boolean;
}

type TicketSource = Pick<
  ClipboardItem,
  "codeLanguageName" | "codeLines" | "isSensitive" | "kind" | "subKind"
> & { summary?: string | null };

/**
 * The ticket an ordinary text item names, or null. The card's shape and its tint both ask here,
 * so they always agree. Codes in lowercase stay text: `top-10` and `sk-2342` look the same.
 */
export function getTicket(item: TicketSource): Ticket | null {
  const { codeLanguageName, codeLines, isSensitive, kind, subKind } = item;
  const isText = subKind === null || subKind === "rtf" || subKind === "html";
  if (kind !== "text" || !isText || isSensitive) return null;
  if (codeLines || codeLanguageName) return null;

  return parseTicket(item.summary?.trim() ?? "");
}

function parseTicket(text: string): Ticket | null {
  if (text.length > MAX_TICKET_CHARS || /[\r\n]/.test(text)) return null;

  const code = TICKET_CODE.exec(text);
  const title = TICKET_TITLE.exec(text);
  const [, project, number, titleText] =
    code ?? title ?? TICKET_BRANCH.exec(text) ?? [];
  if (!project || !number || NOT_PROJECTS.has(project)) return null;

  const isBranch = !code && !title;

  return {
    detail: isBranch ? text : (titleText ?? null),
    isBranch,
    number,
    project,
  };
}
