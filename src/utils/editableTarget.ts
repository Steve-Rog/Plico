/**
 * Whether the element itself is a text field: an `<input>`, a `<textarea>` or contenteditable.
 */
export function isEditableElement(target: EventTarget | null) {
  if (!(target instanceof HTMLElement)) return false;
  if (target.isContentEditable) return true;

  const tagName = target.tagName.toLowerCase();

  return tagName === "input" || tagName === "textarea";
}

/**
 * The text field that contains the target (the target itself or an ancestor), if any.
 */
export function findEditableElement(
  target: EventTarget | null,
): HTMLElement | null {
  if (!(target instanceof Element)) return null;

  let element: Element | null = target;
  while (element) {
    if (isEditableElement(element)) return element as HTMLElement;

    element = element.parentElement;
  }

  return null;
}
