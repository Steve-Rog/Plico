import { describe, expect, it } from "vitest";
import {
  type FlipSecret,
  fitsQrCode,
  isMonoFormat,
  resolveFlipKey,
  stepFormat,
} from "./cardFlip";

const press = (key: string, fields = {}, secret: FlipSecret = "none") => {
  return resolveFlipKey(
    {
      altKey: false,
      code: "",
      ctrlKey: false,
      key,
      metaKey: false,
      repeat: false,
      shiftKey: false,
      ...fields,
    },
    secret,
  );
};

describe("resolveFlipKey", () => {
  it("turns, pastes and closes", () => {
    expect(press("ArrowRight")).toEqual({ direction: 1, id: "step" });
    expect(press("ArrowLeft")).toEqual({ direction: -1, id: "step" });
    expect(press("Enter")).toEqual({ id: "paste" });
    expect(press("Escape")).toEqual({ id: "close" });
    expect(press("Enter", { altKey: true })).toEqual({ id: "close" });
  });

  it("changes format with ⌥ / Alt still held", () => {
    expect(press("ArrowRight", { altKey: true })).toEqual({
      direction: 1,
      id: "step",
    });
  });

  it("does nothing on auto-repeat, so a held Enter never pastes", () => {
    expect(press("Enter", { repeat: true })).toEqual({ id: "ignore" });
    expect(press("Enter", { altKey: true, repeat: true })).toEqual({
      id: "ignore",
    });
    expect(press("ArrowRight", { repeat: true })).toEqual({ id: "ignore" });
  });

  it("leaves other keys to the list", () => {
    expect(press("Enter", { shiftKey: true })).toEqual({ id: "leave" });
    expect(press("ArrowRight", { metaKey: true })).toEqual({ id: "leave" });
    expect(press("ArrowRight", { shiftKey: true })).toEqual({ id: "leave" });
    expect(press("a")).toEqual({ id: "leave" });
    expect(press(" ")).toEqual({ id: "leave" });
  });

  it("uncovers a secret with Space and keeps it so while Space is held", () => {
    expect(press(" ", {}, "covered")).toEqual({ id: "reveal" });
    expect(press(" ", { altKey: true }, "covered")).toEqual({ id: "reveal" });
    expect(press(" ", { repeat: true }, "shown")).toEqual({ id: "ignore" });
    expect(press(" ", {}, "shown")).toEqual({ id: "ignore" });
  });

  it.each(["Alt", "Control", "Meta", "Shift"])(
    "ignores %s on its own",
    (key) => {
      expect(press(key)).toBeNull();
    },
  );
});

describe("stepFormat", () => {
  it("goes around at both ends", () => {
    expect(stepFormat(0, 1, 3)).toBe(1);
    expect(stepFormat(2, 1, 3)).toBe(0);
    expect(stepFormat(0, -1, 3)).toBe(2);
  });
});

describe("fitsQrCode", () => {
  it("counts bytes, not characters", () => {
    expect(fitsQrCode("a".repeat(600))).toBe(true);
    expect(fitsQrCode("a".repeat(601))).toBe(false);
    expect(fitsQrCode("è".repeat(301))).toBe(false);
  });
});

describe("isMonoFormat", () => {
  it("keeps monospace for code and Markdown", () => {
    expect(isMonoFormat("jsonPretty")).toBe(true);
    expect(isMonoFormat("uppercase")).toBe(false);
  });
});
