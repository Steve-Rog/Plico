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

const rustQuoted =
  /r(#*)"[\s\S]*?"\1|"(?:\\[\s\S]|[^"\\])*"|'(?:\\.|[^'\\\r\n])'/u;

/** Strips Rust comments while preserving quoted text such as `domain://action`. */
function stripRustComments(source: string) {
  const tokens = new RegExp(
    String.raw`${rustQuoted.source}|\/\/[^\r\n]*|\/\*`,
    "gu",
  );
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

/** Advances past an optional Rust turbofish before a call or in its target expression. */
function skipRustTypeArguments(tokens: string[], start: number) {
  if (tokens[start] !== "::" || tokens[start + 1] !== "<") return start;

  let depth = 1;
  let cursor = start + 2;
  for (; cursor < tokens.length && depth > 0; cursor += 1) {
    if (tokens[cursor] === "<") depth += 1;
    if (tokens[cursor] === ">") depth -= 1;
  }

  return cursor;
}

/** Finds inline event names in Tauri emits without inspecting targets or payloads. */
function readInlineRustEvents(source: string) {
  const tokens =
    stripRustComments(source).match(
      new RegExp(
        String.raw`${rustQuoted.source}|::|->|\w+|[.()[\]{},<>]`,
        "gu",
      ),
    ) ?? [];
  const events: string[] = [];

  for (const [index, method] of tokens.entries()) {
    const access = tokens[index - 1];
    if (
      !/^emit(?:_to|_filter)?$/u.test(method) ||
      (access !== "." && access !== "::")
    ) {
      continue;
    }
    const opening = skipRustTypeArguments(tokens, index + 1);
    if (tokens[opening] !== "(") continue;

    // Associated calls take the emitter first, and emit_to adds a target before the name.
    let remaining = Number(access === "::") + Number(method === "emit_to");
    let depth = 0;
    for (let cursor = opening + 1; cursor < tokens.length; cursor += 1) {
      const token = tokens[cursor];
      if (remaining === 0) {
        const event = /^(?:r#*)?"([^"\s]+:\/\/[^"\s]+)"#*$/u.exec(token);
        if (event && tokens[cursor + 1] === ",") events.push(event[1]);
        break;
      }

      if (token === "::" && tokens[cursor + 1] === "<") {
        cursor = skipRustTypeArguments(tokens, cursor) - 1;
        continue;
      }
      if (token === ")" && depth === 0) break;
      if (token === "," && depth === 0) remaining -= 1;
      if (token === "(" || token === "[" || token === "{") depth += 1;
      if (token === ")" || token === "]" || token === "}") depth -= 1;
    }
  }

  return events;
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

  it("mirrors the explicit LAN command constants", () => {
    const source = stripRustComments(
      readFileSync(join(rustSource, "commands/lan.rs"), "utf8"),
    );
    const rust = /const LAN_COMMANDS[^=]*=\s*&\[([\s\S]*?)\];/u.exec(source);
    expect(rust).not.toBeNull();

    const names = Array.from(
      (rust?.[1] ?? "").matchAll(/__tauri_command_name_(lan_\w+)!\(\)/gu),
      (match) => {
        return match[1];
      },
    );
    const frontend = Object.values(TAURI_COMMAND).filter((command) => {
      return command.startsWith("lan_");
    });
    expect(names.sort()).toEqual(frontend.sort());
  });

  it("uses constants for Tauri event names emitted by Rust", () => {
    expect(readRustSources(rustSource).flatMap(readInlineRustEvents)).toEqual(
      [],
    );
  });

  it("finds inline event names and ignores comments, targets and payloads", () => {
    const source = `
      app.emit("direct://event", ());
      app.emit_to(target("left, right", [1, 2]), r#"targeted://event"#, ());
      Emitter::emit_filter(&app, "filtered://event", (), |_| true);
      app.emit_to::<Option<Event>>(target::<Window, Label>(), "generic://event", None);
      app.emit_to("target://label", EVENT, "payload://text");
      app.emit(EVENT, "payload://text");
      // app.emit("commented://event", ());
      let sample = r#"app.emit("quoted://event", ())"#;
    `;

    expect(readInlineRustEvents(source)).toEqual([
      "direct://event",
      "targeted://event",
      "filtered://event",
      "generic://event",
    ]);
  });

  it("mirrors Rust event constants and lists webview-only events", () => {
    const emitted = readRustSources(rustSource).flatMap(readRustEvents);
    expect(new Set(Object.values(TAURI_EVENT))).toEqual(
      new Set([...emitted, ...frontendOnlyEvents]),
    );
  });

  it("mirrors the serialized clipboard menu actions", () => {
    const rust = stripRustComments(
      readFileSync(join(rustSource, "menu/clipboard_item.rs"), "utf8"),
    );
    const ts = readFileSync(
      new URL("../types/clipboard.ts", import.meta.url),
      "utf8",
    );
    const rustEnum =
      /#\[serde\(rename_all = "camelCase"\)\]\s*pub enum ClipboardMenuAction\s*\{\s*((?:[A-Z]\w*,\s*)+)\}/u.exec(
        rust,
      );
    const tsUnion =
      /export type ClipboardAction\s*=\s*((?:\|\s*"\w+"\s*)+);/u.exec(ts);
    expect(rustEnum).not.toBeNull();
    expect(tsUnion).not.toBeNull();

    const serialized = Array.from(
      (rustEnum?.[1] ?? "").matchAll(/[A-Z]\w*/gu),
      ([variant]) => {
        return variant[0].toLowerCase() + variant.slice(1);
      },
    );
    const declared = Array.from(
      (tsUnion?.[1] ?? "").matchAll(/"(\w+)"/gu),
      (match) => {
        return match[1];
      },
    );
    expect(declared.sort()).toEqual(serialized.sort());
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
