import { describe, expect, it } from "vitest";
import { formatBytes } from "./format";

describe("formatBytes", () => {
  it("keeps bytes whole", () => {
    expect(formatBytes(0)).toBe("0 B");
    expect(formatBytes(1023)).toBe("1023 B");
  });

  it("shows one decimal below 10 of a unit and none above", () => {
    expect(formatBytes(1536)).toBe("1.5 KB");
    expect(formatBytes(15 * 1024)).toBe("15 KB");
    expect(formatBytes(1.2 * 1024 ** 3)).toBe("1.2 GB");
  });

  it("picks the unit and decimals after rounding", () => {
    expect(formatBytes(10 * 1024 - 1)).toBe("10 KB");
    expect(formatBytes(9.94 * 1024)).toBe("9.9 KB");
    expect(formatBytes(9.96 * 1024)).toBe("10 KB");
    expect(formatBytes(1024 ** 2 - 1)).toBe("1.0 MB");
    expect(formatBytes(1023.4 * 1024)).toBe("1023 KB");
    expect(formatBytes(1024 ** 3 - 1)).toBe("1.0 GB");
    expect(formatBytes(1024 ** 2)).toBe("1.0 MB");
  });

  it("stops at terabytes", () => {
    expect(formatBytes(1024 ** 5 - 1)).toBe("1024 TB");
    expect(formatBytes(2048 * 1024 ** 4)).toBe("2048 TB");
  });

  it("uses the locale's decimal mark", () => {
    expect(formatBytes(1536, "it-IT")).toBe("1,5 KB");
    expect(formatBytes(1023, "it-IT")).toBe("1023 B");
  });
});
