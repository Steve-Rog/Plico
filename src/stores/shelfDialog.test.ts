import { beforeEach, describe, expect, it } from "vitest";
import {
  isShelfDialogOpen,
  registerShelfDialog,
  shelfDialogState,
} from "./shelfDialog";

describe("shelf dialog registry", () => {
  beforeEach(() => {
    shelfDialogState.openCount = 0;
  });

  it("is closed with no dialog", () => {
    expect(isShelfDialogOpen()).toBe(false);
  });

  it("stays open until every stacked dialog closed", () => {
    const closeNote = registerShelfDialog();
    const closeConfirm = registerShelfDialog();

    closeConfirm();
    expect(isShelfDialogOpen()).toBe(true);

    closeNote();
    expect(isShelfDialogOpen()).toBe(false);
  });

  it("ignores a second close of the same dialog", () => {
    const closeFirst = registerShelfDialog();
    const closeSecond = registerShelfDialog();

    closeFirst();
    closeFirst();

    expect(isShelfDialogOpen()).toBe(true);

    closeSecond();
    expect(shelfDialogState.openCount).toBe(0);
  });
});
