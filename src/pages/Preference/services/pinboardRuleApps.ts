import type { ClipboardApp, ClipboardPlatform } from "@/types/clipboard";

type RuleSource = Pick<ClipboardApp, "id" | "platform" | "ruleMatchKey">;

/**
 * Prefers the original app row, then the local alias Rust uses for filing.
 */
export function resolveRuleSourceApp<T extends RuleSource>(
  apps: readonly T[],
  source: RuleSource,
  localPlatform: ClipboardPlatform,
) {
  if (source.platform !== localPlatform) return void 0;

  return (
    apps.find((app) => {
      return app.platform === localPlatform && app.id === source.id;
    }) ??
    apps.find((app) => {
      return (
        app.platform === localPlatform &&
        app.ruleMatchKey === source.ruleMatchKey
      );
    })
  );
}
