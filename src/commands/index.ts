/**
 * The frontend's only entry point for Tauri commands. The wrappers live in one file per domain
 * (`clipboard`, `data`, `lan`, `onboarding`, `pasteStack`, `settings`, `trayPanel`, `update`, `window`) and are re-exported here.
 *
 * Rules:
 * - each `#[tauri::command]` has **exactly one** TS wrapper in this folder, named like the Rust
 *   function in camelCase.
 * - callers always `import { foo } from "@/commands"`; **never** a bare `invoke` or the
 *   `TAURI_COMMAND` constants.
 * - errors are handled in one place (`call` in `./core`): on failure log + antd message error toast,
 *   then rethrow. Callers use `try/catch` only to decide what to do on success; **no second
 *   error toast**.
 */

export * from "./clipboard";
export * from "./data";
export * from "./lan";
export * from "./onboarding";
export * from "./pasteStack";
export * from "./pinboardRules";
export * from "./settings";
export * from "./trayPanel";
export * from "./types";
export * from "./update";
export * from "./window";
