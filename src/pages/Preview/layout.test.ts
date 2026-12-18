import { describe, expect, it } from "vitest";
import type {
  ClipboardPreviewLayout,
  ClipboardPreviewPayload,
} from "@/commands";
import { resolveConnector } from "./geometry";
import {
  rectStyle,
  resolveDynamicPanelRect,
  resolveEffectivePanelSize,
  resolveMeasurePanelStyle,
  resolvePanelOrigin,
} from "./layout";

const LAYOUT: ClipboardPreviewLayout = {
  overlayRect: { height: 900, left: 0, top: 0, width: 1200 },
  panelRect: { height: 480, left: 560, top: 210, width: 480 },
  placement: "right",
  sourceRect: { height: 100, left: 400, top: 400, width: 120 },
};
const MEASURED = { height: 180, width: 320 };
const PAYLOAD: ClipboardPreviewPayload = {
  codeLanguageName: null,
  codeLines: null,
  createdAt: "2026-01-01T00:00:00Z",
  files: [],
  id: "fixture",
  imageExists: false,
  imageHeight: null,
  imagePath: null,
  imageWidth: null,
  isSensitive: false,
  kind: "text",
  size: null,
  sourceDeviceName: null,
  subKind: null,
  text: null,
  totalFiles: 0,
  updatedAt: "2026-01-01T00:00:00Z",
};
const FILE = {
  exists: true,
  isDir: false,
  isImage: false,
  name: "fixture",
  path: "/fixture",
  size: null,
};

describe("resolveDynamicPanelRect", () => {
  it.each([
    ["right", 560, 360],
    ["left", 40, 360],
    ["bottom", 300, 540],
    ["top", 300, 180],
  ] as const)(
    "centers the preview on the source axis for %s",
    (placement, left, top) => {
      expect(
        resolveDynamicPanelRect({ ...LAYOUT, placement }, MEASURED),
      ).toEqual({
        ...MEASURED,
        left,
        top,
      });
    },
  );

  it("caps content larger than the monitor at the provided panel size", () => {
    expect(
      resolveDynamicPanelRect(LAYOUT, { height: 2000, width: 3000 }),
    ).toEqual({ height: 480, left: 560, top: 210, width: 480 });
  });

  it("clamps position on a secondary monitor with a negative origin", () => {
    expect(
      resolveDynamicPanelRect(
        {
          ...LAYOUT,
          overlayRect: { height: 900, left: -1600, top: -300, width: 1200 },
          placement: "left",
          sourceRect: { height: 100, left: -1450, top: -140, width: 120 },
        },
        MEASURED,
      ),
    ).toEqual({ ...MEASURED, left: -1568, top: -180 });
  });

  it("fits a tiny screen when Rust provides a matching panel cap", () => {
    const overlayRect = { height: 120, left: 0, top: 0, width: 160 };
    const panelRect = { height: 56, left: 32, top: 32, width: 96 };

    expect(
      resolveDynamicPanelRect({ ...LAYOUT, overlayRect, panelRect }, MEASURED),
    ).toEqual(panelRect);
  });

  it.todo(
    "shrinks the panel to the available inset when the Rust cap exceeds a tiny overlay",
  );
});

describe("resolvePanelOrigin", () => {
  it.each([
    ["right", "0px 90px"],
    ["left", "320px 90px"],
    ["bottom", "160px 0px"],
    ["top", "160px 180px"],
  ] as const)(
    "grows the %s panel from the connector's end",
    (placement, origin) => {
      const layout = { ...LAYOUT, placement };
      const panelRect = resolveDynamicPanelRect(layout, MEASURED);
      const connector = resolveConnector(layout.sourceRect, panelRect);

      expect(resolvePanelOrigin(panelRect, connector.target)).toBe(origin);
    },
  );
});

describe("preview content sizing", () => {
  it.each([
    ["no payload", null, MEASURED],
    ["empty text", PAYLOAD, { height: 144, width: 480 }],
    [
      "wrapped wide text",
      { ...PAYLOAD, text: "漢".repeat(50) },
      { height: 124, width: 480 },
    ],
    [
      "one file",
      { ...PAYLOAD, files: [FILE], kind: "files", totalFiles: 1 },
      { height: 104, width: 480 },
    ],
    [
      "truncated files",
      { ...PAYLOAD, files: [FILE], kind: "files", totalFiles: 2 },
      { height: 144, width: 480 },
    ],
    [
      "known image dimensions",
      { ...PAYLOAD, imageHeight: 600, imageWidth: 2400, kind: "image" },
      { height: 192, width: 480 },
    ],
    ["missing image dimensions", { ...PAYLOAD, kind: "image" }, MEASURED],
  ] satisfies Array<[string, ClipboardPreviewPayload | null, typeof MEASURED]>)(
    "sizes %s",
    (_label, payload, expected) => {
      expect(resolveEffectivePanelSize(LAYOUT, MEASURED, payload)).toEqual(
        expected,
      );
    },
  );

  it.each([
    [120, 120, 120],
    [320, 288, 320],
    [800, 288, 480],
  ])(
    "aligns the measuring width with a panel cap of %i px",
    (width, minWidth, maxWidth) => {
      const panelRect = { ...LAYOUT.panelRect, width };
      expect(resolveMeasurePanelStyle({ ...LAYOUT, panelRect })).toEqual({
        maxWidth,
        minWidth,
      });
    },
  );

  it("passes signed coordinates through to the absolute positioning style", () => {
    const rect = { height: 100, left: -40, top: -60, width: 120 };
    expect(rectStyle(rect)).toEqual(rect);
  });
});
