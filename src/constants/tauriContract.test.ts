import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import { TAURI_COMMAND } from "./commands";
import { TAURI_EVENT } from "./events";

const rustSource = fileURLToPath(
  new URL("../../src-tauri/src/", import.meta.url),
);

const frontendOnlyEvents = [
  // The context menu forwards key presses to its submenu webview via emitTo.
  "context-submenu://key",
];

/** Read the platform-independent source tree, including cfg-gated modules. */
function readRustSources(directory: string): string[] {
  return readdirSync(directory, { withFileTypes: true }).flatMap((entry) => {
    const path = join(directory, entry.name);
    if (entry.isDirectory()) return readRustSources(path);
    if (entry.isFile() && entry.name.endsWith(".rs")) {
      return [readFileSync(path, "utf8")];
    }

    return [];
  });
}

/** Strips Rust comments while preserving quoted text such as `domain://action`. */
function stripRustComments(source: string) {
  const tokens =
    /r(#*)"[\s\S]*?"\1|"(?:\\[\s\S]|[^"\\])*"|'(?:\\.|[^'\\\r\n])'|\/\/[^\r\n]*|\/\*/gu;
  const blockDelimiters = /\/\*|\*\//gu;
  let clean = "";
  let previousEnd = 0;

  for (let match = tokens.exec(source); match; match = tokens.exec(source)) {
    const token = match[0];
    if (!token.startsWith("/")) continue;

    clean += `${source.slice(previousEnd, match.index)} `;
    if (token === "/*") {
      blockDelimiters.lastIndex = tokens.lastIndex;
      let depth = 1;
      while (depth > 0) {
        const delimiter = blockDelimiters.exec(source);
        if (!delimiter) return clean;

        depth += delimiter[0] === "/*" ? 1 : -1;
      }
      tokens.lastIndex = blockDelimiters.lastIndex;
    }

    previousEnd = tokens.lastIndex;
  }

  return clean + source.slice(previousEnd);
}

/** Collects `domain://action` constants from uncommented Rust source. */
function readRustEvents(source: string) {
  return Array.from(
    stripRustComments(source).matchAll(
      /\bconst\s+\w+\s*:\s*&str\s*=\s*"([\w-]+:\/\/[\w-]+)"\s*;/gu,
    ),
    (match) => {
      return match[1];
    },
  );
}

describe("Tauri contracts", () => {
  it("mirrors every registered Rust command", () => {
    const source = stripRustComments(
      readFileSync(join(rustSource, "lib.rs"), "utf8"),
    );
    const handler = /tauri::generate_handler!\[([\s\S]*?)\]\)/u.exec(source);
    expect(handler).not.toBeNull();

    // Most commands use commands::; the native popup is registered from menu::clipboard_item.
    const entries = handler?.[1] ?? "";
    const registered = Array.from(
      entries.matchAll(/(?:\w+::)+(\w+)(?=\s*(?:,|$))/gu),
      (match) => {
        return match[1];
      },
    );
    expect(new Set(registered)).toEqual(new Set(Object.values(TAURI_COMMAND)));
  });

  it("mirrors Rust event constants and lists webview-only events", () => {
    const emitted = readRustSources(rustSource).flatMap(readRustEvents);
    expect(new Set(Object.values(TAURI_EVENT))).toEqual(
      new Set([...emitted, ...frontendOnlyEvents]),
    );
  });

  it("ignores event declarations in Rust comments", () => {
    const source = `
      // const RETIRED: &str = "window://retired";
      /* /* Nested comment */ const OLD: &str = "window://old"; */
      const SAMPLE: &str = r#"/* this is quoted text */"#;
      pub const LIVE: &str = "window://live"; // comment after a valid event
    `;

    expect(readRustEvents(source)).toEqual(["window://live"]);
  });
});
