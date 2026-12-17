/**
 * External links of the project, kept here instead of spread over components.
 */
export const GITHUB_URL = "https://github.com/Steve-Rog/Plico";

/** Plico's website; the same two pages as the tray entry in `src-tauri/src/tray/mod.rs`. */
export const WEBSITE_URL = "https://plico-site.vercel.app/";
export const WEBSITE_URL_IT = "https://plico-site.vercel.app/it/";

/**
 * The website page for an app language: the Italian page for Italian, the English one otherwise.
 */
export function getWebsiteUrl(language: string) {
  return language === "it-IT" ? WEBSITE_URL_IT : WEBSITE_URL;
}
