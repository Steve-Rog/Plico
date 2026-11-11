/**
 * Resets the reading position when switching tab or section, so there is no vertical scroll jump.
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
 */
export function scrollHighlightedSetting(
  container: HTMLDivElement | null,
  settingId: string,
  reduceMotion: boolean,
) {
  if (!container) return;

  const target = container.querySelector<HTMLElement>(
    `[data-preference-setting-id="${settingId}"]`,
  );
  if (!target) return;

  target.scrollIntoView({
    behavior: reduceMotion ? "auto" : "smooth",
    block: "center",
  });
}
