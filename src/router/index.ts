import { createHashRouter } from "react-router";
import Clipboard from "@/pages/Clipboard";

/**
 * One route per window. The shelf (`/`) is bundled with the entry; every other window loads its
 * page chunk on demand, so the shelf webview does not parse Preferences, Onboarding, Preview or
 * Update code.
 */
export const router = createHashRouter([
  {
    Component: Clipboard,
    path: "/",
  },
  {
    lazy: async () => {
      const { default: Component } = await import("@/pages/Preference");

      return { Component };
    },
    path: "/preference",
  },
  {
    lazy: async () => {
      const { default: Component } = await import("@/pages/Onboarding");

      return { Component };
    },
    path: "/onboarding",
  },
  {
    lazy: async () => {
      const { default: Component } = await import("@/pages/ContextMenu");

      return { Component };
    },
    path: "/context-menu",
  },
  {
    lazy: async () => {
      const { ContextSubmenu } = await import("@/pages/ContextMenu");

      return { Component: ContextSubmenu };
    },
    path: "/context-submenu",
  },
  {
    lazy: async () => {
      const { default: Component } = await import("@/pages/Preview");

      return { Component };
    },
    path: "/preview",
  },
  {
    lazy: async () => {
      const { default: Component } = await import("@/pages/Update");

      return { Component };
    },
    path: "/update",
  },
]);
