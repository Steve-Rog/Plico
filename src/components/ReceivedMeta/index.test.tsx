import { renderToStaticMarkup } from "react-dom/server";
import { expect, it } from "vitest";
import ReceivedMeta from ".";

it("cuts the device name and never what follows it", () => {
  const html = renderToStaticMarkup(
    <ReceivedMeta from="From PC & Mac" meta="82 characters" />,
  );

  expect(html).toContain('<span class="truncate">From PC &amp; Mac</span>');
  expect(html).toContain(
    '<span class="shrink-0 whitespace-pre"> · 82 characters</span>',
  );
});

it("shows only the metadata of a local card", () => {
  expect(renderToStaticMarkup(<ReceivedMeta meta="82 characters" />)).toBe(
    '<div class="truncate">82 characters</div>',
  );
});
