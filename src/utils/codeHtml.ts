import DOMPurify from "dompurify";

/** Classes Rust puts on colored code spans (`transform/highlight.rs`). */
const HIGHLIGHT_CLASS = /^hl-[a-z]+$/;

/**
 * Sanitizes colored code from Rust: only `<span>` with `hl-*` classes survives, so the HTML can
 * never carry markup or app classes of its own even if the escaping upstream were wrong.
 */
export function sanitizeCodeHtml(html: string) {
  const fragment = DOMPurify.sanitize(html, {
    ALLOW_ARIA_ATTR: false,
    ALLOW_DATA_ATTR: false,
    ALLOWED_ATTR: ["class"],
    ALLOWED_TAGS: ["span"],
    RETURN_DOM_FRAGMENT: true,
  });

  for (const span of fragment.querySelectorAll("span")) {
    const classes = [...span.classList].filter((name) => {
      return HIGHLIGHT_CLASS.test(name);
    });
    span.className = classes.join(" ");
  }

  const holder = document.createElement("div");
  holder.append(fragment);

  return holder.innerHTML;
}
