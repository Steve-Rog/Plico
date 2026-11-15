import { createHashRouter } from "react-router";
import Clipboard from "@/pages/Clipboard";
import {
  RootErrorBoundary,
  RootHydrateFallback,
  RootLayout,
} from "./RootRoute";

/**
 * One route per window. The shelf (`/`) is bundled with the entry; every other page loads its
 * chunk on demand, so the shelf webview parses no other window's code.
 */
const PAGE_ROUTES = [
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
      const { default: Component } = await import("@/pages/PasteStack");

      return { Component };
    },
    path: "/paste-stack",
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
      const { default: Component } = await import("@/pages/TextEditor");

      return { Component };
    },
    path: "/text-editor",
  },
  // Only opened while the Rust updater is on (`update::UPDATES_ENABLED`, off until Plico has its
  // own signed update channel); kept so turning the flag on needs no UI work.
  {
    lazy: async () => {
      const { default: Component } = await import("@/pages/Update");

      return { Component };
    },
    path: "/update",
  },
];

export const router = createHashRouter([
  {
    Component: RootLayout,
    children: PAGE_ROUTES,
    ErrorBoundary: RootErrorBoundary,
    HydrateFallback: RootHydrateFallback,
  },
]);
