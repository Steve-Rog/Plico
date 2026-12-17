/**
 * Type-to-search helpers shared by the shelf header and the card list.
 *
 * On macOS the shelf keeps its search box focused, even when it looks idle, so the first key
 * already lands in a text field: only then can macOS compose dead keys (⌥E then E → é), ⌥
 * characters and IME text (Pinyin, Japanese). The list shortcuts therefore see the search box as
 * the event target and use these helpers to tell real text editing from plain list navigation.
 */

/**
 * Value and selection of the search box, as read from its `<input>`.
 */
export interface SearchFieldState {
  selectionEnd: number | null;
  selectionStart: number | null;
  value: string;
}

/**
 * Whether the key is part of an IME or dead-key composition, so it belongs to the text field.
 * WebKit sends `keyCode` 229 also for the key that commits a composition (Enter in Pinyin), after
 * `compositionend`, with `isComposing` already false.
 */
export function isCompositionKey(
  event: Pick<KeyboardEvent, "isComposing" | "key" | "keyCode">,
) {
  return (
    event.isComposing ||
    event.keyCode === 229 ||
    event.key === "Process" ||
    event.key === "Dead"
  );
}

/**
 * Whether a key typed outside any text field adds a character to the query: one printed
 * character (⌥ characters included), no ⌘ / Ctrl. Space counts only once a query exists, so a
 * Space on an empty query stays the preview key.
 */
export function isTypedCharacter(
  event: Pick<KeyboardEvent, "ctrlKey" | "key" | "metaKey">,
  hasQuery: boolean,
) {
  if (event.metaKey || event.ctrlKey) return false;
  if (Array.from(event.key).length !== 1) return false;

  return event.key !== " " || hasQuery;
}

/**
 * The shelf search box when it is the event target (marked `data-allow-global-keyboard`).
 */
export function getSearchField(target: EventTarget | null) {
  if (!(target instanceof HTMLInputElement)) return null;
  if (target.dataset.allowGlobalKeyboard !== "true") return null;

  return target;
}

/**
 * Whether the key went to the shelf search box while it holds text, so caret keys (Home / End,
 * ⌘←/→ on macOS) belong to the text instead of the cards or the tabs.
 */
export function isCaretInSearch(event: Pick<KeyboardEvent, "target">) {
  const field = getSearchField(event.target);

  return Boolean(field && searchFieldHasText(field));
}

/**
 * Replaces the text of an `<input>` the way typing does, so React and antd's own value state see
 * it. Writing `input.value` alone is undone by antd's next render.
 */
export function replaceInputValue(input: HTMLInputElement, value: string) {
  const setValue = Object.getOwnPropertyDescriptor(
    HTMLInputElement.prototype,
    "value",
  )?.set;

  setValue?.call(input, value);
  input.dispatchEvent(new Event("input", { bubbles: true }));
}

/**
 * Whether the search box holds text, so Space / ⌘Z act on the text instead of the list.
 */
export function searchFieldHasText(field: SearchFieldState) {
  return field.value.length > 0;
}

/**
 * Whether part of the search text is selected, so ⌘C copies it instead of the active card.
 */
export function searchFieldHasSelection(field: SearchFieldState) {
  return field.selectionStart !== field.selectionEnd;
}
