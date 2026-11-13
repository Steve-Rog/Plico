import { describe, expect, it } from "vitest";
import {
  isCompositionKey,
  isTypedCharacter,
  searchFieldHasSelection,
  searchFieldHasText,
} from "./typeToSearch";

/**
 * A minimal keyboard event: only the fields the type-to-search helpers read.
 */
const keyEvent = (key: string, fields: Partial<KeyboardEvent> = {}) => {
  return {
    ctrlKey: false,
    isComposing: false,
    key,
    keyCode: 0,
    metaKey: false,
    ...fields,
  } as KeyboardEvent;
};

describe("isCompositionKey", () => {
  it("flags keys inside a composition", () => {
    expect(isCompositionKey(keyEvent("n", { isComposing: true }))).toBe(true);
  });

  it("flags the WebKit key that commits a composition", () => {
    expect(isCompositionKey(keyEvent("Enter", { keyCode: 229 }))).toBe(true);
  });

  it("flags dead keys and IME process keys", () => {
    expect(isCompositionKey(keyEvent("Dead"))).toBe(true);
    expect(isCompositionKey(keyEvent("Process"))).toBe(true);
  });

  it("leaves plain list keys alone", () => {
    expect(isCompositionKey(keyEvent("Enter", { keyCode: 13 }))).toBe(false);
    expect(isCompositionKey(keyEvent("ArrowLeft", { keyCode: 37 }))).toBe(
      false,
    );
    expect(isCompositionKey(keyEvent("Escape", { keyCode: 27 }))).toBe(false);
  });
});

describe("isTypedCharacter", () => {
  it("accepts printed characters, ⌥ characters and accents", () => {
    expect(isTypedCharacter(keyEvent("a"), false)).toBe(true);
    expect(isTypedCharacter(keyEvent("@", { altKey: true }), false)).toBe(true);
    expect(isTypedCharacter(keyEvent("•", { altKey: true }), false)).toBe(true);
    expect(isTypedCharacter(keyEvent("é"), false)).toBe(true);
    expect(isTypedCharacter(keyEvent("𝒜"), false)).toBe(true);
  });

  it("rejects named keys and ⌘ / Ctrl shortcuts", () => {
    expect(isTypedCharacter(keyEvent("Dead"), false)).toBe(false);
    expect(isTypedCharacter(keyEvent("Enter"), false)).toBe(false);
    expect(isTypedCharacter(keyEvent("c", { metaKey: true }), false)).toBe(
      false,
    );
    expect(isTypedCharacter(keyEvent("c", { ctrlKey: true }), false)).toBe(
      false,
    );
  });

  it("types Space only once a query exists", () => {
    expect(isTypedCharacter(keyEvent(" "), false)).toBe(false);
    expect(isTypedCharacter(keyEvent(" "), true)).toBe(true);
  });
});

describe("search field state", () => {
  it("tells an empty box from one with text", () => {
    const empty = { selectionEnd: 0, selectionStart: 0, value: "" };
    const typed = { selectionEnd: 3, selectionStart: 3, value: "abc" };

    expect(searchFieldHasText(empty)).toBe(false);
    expect(searchFieldHasText(typed)).toBe(true);
  });

  it("sees a selection only when it is not collapsed", () => {
    const caret = { selectionEnd: 2, selectionStart: 2, value: "abc" };
    const selected = { selectionEnd: 3, selectionStart: 0, value: "abc" };

    expect(searchFieldHasSelection(caret)).toBe(false);
    expect(searchFieldHasSelection(selected)).toBe(true);
  });
});
