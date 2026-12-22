import { describe, expect, it } from "vitest";
import { getTicket } from "./ticket";

const text = {
  isSensitive: false,
  kind: "text",
  subKind: null,
} as const;

describe("getTicket", () => {
  it.each([
    ["SK-2342", "SK", "2342", null, false],
    ["  OPS-87\n", "OPS", "87", null, false],
    ["SK-2342 Fix the login", "SK", "2342", "Fix the login", false],
    ["SK-2342: fix the login", "SK", "2342", "fix the login", false],
    ["[WEB2-15] Nuova home", "WEB2", "15", "Nuova home", false],
    ["SK-2342 - Fix", "SK", "2342", "Fix", false],
    ["SK-2342-fix-login", "SK", "2342", "SK-2342-fix-login", true],
    ["feature/SK-2342_fix", "SK", "2342", "feature/SK-2342_fix", true],
    ["feature/SK-2342", "SK", "2342", "feature/SK-2342", true],
  ])("reads %j", (summary, project, number, detail, isBranch) => {
    expect(getTicket({ ...text, summary })).toEqual({
      detail,
      isBranch,
      number,
      project,
    });
  });

  it.each([
    "UTF-8",
    "SHA-256",
    "COVID-19 è tornato",
    "CVE-2024-1234",
    "ISO-8859-1",
    "A-12",
    "sk-2342",
    "SK-0",
    "SK-2342567",
    "WH-1000XM5",
    "Vedi SK-2342",
    "SK-2342, SK-2343",
    "SK-2342\nSK-2343",
    `SK-2342 ${"a".repeat(140)}`,
    "",
  ])("leaves %j as text", (summary) => {
    expect(getTicket({ ...text, summary })).toBeNull();
  });

  it("reads only ordinary text", () => {
    const summary = "SK-2342";

    expect(getTicket({ ...text, isSensitive: true, summary })).toBeNull();
    expect(getTicket({ ...text, codeLines: ["x"], summary })).toBeNull();
    expect(getTicket({ ...text, subKind: "url", summary })).toBeNull();
    expect(getTicket({ ...text, subKind: "html", summary })).not.toBeNull();
    expect(getTicket({ ...text, summary: null })).toBeNull();
  });
});
