/**
 * Resets the reading position when switching page, so there is no vertical scroll jump.
 */
export function resetContentScroll(container: HTMLDivElement | null) {
  if (!container) return;

  container.scrollTo({
    behavior: "auto",
    top: 0,
  });
}

/**
 * After a search jump, scrolls the target setting into view so the user sees where it landed.
 * Returns `false` while the setting's page is not mounted yet: the previous one fades out first.
 * No smooth scroll: the page is still fading in, and the row pulses to show where it is.
 */
export function scrollHighlightedSetting(
  container: HTMLDivElement | null,
  settingId: string,
): boolean {
  if (!container) return false;

  const target = container.querySelector<HTMLElement>(
    `[data-preference-setting-id="${settingId}"]`,
  );
  if (!target) return false;

  target.scrollIntoView({
    behavior: "auto",
    block: "center",
  });

  return true;
}
