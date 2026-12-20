import { describe, expect, it } from "vitest";
import { decodeLinkPath, linkParts } from "./linkPath";

describe("decodeLinkPath", () => {
  it.each([
    ["/caff%C3%A8?q=t%C3%A8", "/caffè?q=tè"],
    ["/download/%E2%80%AEfdp.exe", "/download/fdp.exe"],
    ["/a%E2%80%8Eb%E2%80%8Fc%E2%81%A6d%E2%81%A9e%E2%80%AAf", "/abcdef"],
    ["/bad%E0%A4%A", "/bad%E0%A4%A"],
  ])("shows %s as %s", (path, shown) => {
    expect(decodeLinkPath(path)).toBe(shown);
  });
});

describe("linkParts", () => {
  it.each([
    [" www.example.com/caff%C3%A8?lang=it ", "example.com", "/caffè?lang=it"],
    ["https://example.com/?lang=it#footer", "example.com", "?lang=it"],
    ["https://éxample.com", "xn--xample-9ua.com", ""],
    ["https://[2001:db8:", "", "https://[2001:db8:"],
  ])("extracts the host and visible path of %s", (text, host, path) => {
    expect(linkParts(text)).toEqual({ host, path });
  });
});
