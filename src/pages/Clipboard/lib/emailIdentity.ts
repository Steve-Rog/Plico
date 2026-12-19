const GENERIC_MAILBOXES = new Set([
  "admin",
  "contact",
  "contatti",
  "hello",
  "info",
  "mail",
  "newsletter",
  "no-reply",
  "noreply",
  "office",
  "sales",
  "support",
  "team",
]);

/** Generic second-level labels used under country codes (`co.uk`, `com.br`). */
const COUNTRY_SECOND_LEVELS = new Set([
  "ac",
  "co",
  "com",
  "edu",
  "gov",
  "net",
  "org",
]);

/**
 * Derives a display name and initials from an email summary for the shelf.
 */
export function emailIdentity(address: string) {
  const value = address.trim().replace(/^mailto:/i, "");
  const at = value.lastIndexOf("@");
  const local = at === -1 ? "" : value.slice(0, at).split("+")[0];
  const domain = at === -1 ? "" : value.slice(at + 1);
  const tokens = local
    .split(/[._-]+/)
    .map((token) => {
      return token.replace(/\d+$/, "");
    })
    .filter((token) => {
      return [...token].length > 1;
    });

  const labels = domain.split(".");
  let domainLabel = labels[labels.length - 2];
  // `example.co.uk`: under a two-letter country code, skip a generic second level.
  if (
    labels.length > 2 &&
    labels[labels.length - 1].length === 2 &&
    COUNTRY_SECOND_LEVELS.has(domainLabel.toLowerCase())
  ) {
    domainLabel = labels[labels.length - 3];
  }
  let nameParts = tokens;
  if (GENERIC_MAILBOXES.has(local.toLowerCase()) || tokens.length === 0) {
    nameParts = domainLabel ? [domainLabel] : [];
  }

  const capitalized = nameParts.map((part) => {
    const [first, ...rest] = part;

    return first.toUpperCase() + rest.join("");
  });
  const initials = capitalized
    .slice(0, 2)
    .map((part) => {
      return [...part][0];
    })
    .join("");

  return { initials, name: capitalized.join(" ") };
}
