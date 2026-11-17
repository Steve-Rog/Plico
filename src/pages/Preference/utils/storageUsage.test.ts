import { describe, expect, it } from "vitest";
import { STORAGE_ERROR_BYTES, STORAGE_WARNING_BYTES } from "../constants";
import { storageLevel } from "./storageUsage";

describe("storageLevel", () => {
  it("warns only from 1 GB and 2 GB", () => {
    expect(storageLevel(0)).toBe("normal");
    expect(storageLevel(1_400_000)).toBe("normal");
    expect(storageLevel(STORAGE_WARNING_BYTES - 1)).toBe("normal");
    expect(storageLevel(STORAGE_WARNING_BYTES)).toBe("large");
    expect(storageLevel(STORAGE_ERROR_BYTES - 1)).toBe("large");
    expect(storageLevel(STORAGE_ERROR_BYTES)).toBe("veryLarge");
  });
});
