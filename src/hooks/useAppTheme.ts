import type { Event, UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { useMount, useUnmount } from "ahooks";
import { type ThemeConfig, theme } from "antd";
import { useEffect, useMemo, useRef, useState } from "react";
import { PLICO_COLORS, PLICO_FONT_FAMILY } from "@/constants/brand";
import { MOTION_MS } from "@/constants/motion";
import { WINDOW_LABEL } from "@/constants/windows";
import { usePrefersReducedMotion } from "@/hooks/usePrefersReducedMotion";
import type { Theme as SettingsTheme } from "@/types/settings";
import { log } from "@/utils/log";

type ResolvedTheme = "light" | "dark";
type NativeTheme = ResolvedTheme | null;

/**
 * Ant Design tokens for the Plico identity: coral accent on warm graphite in dark mode, a deeper
 * coral on paper in light mode (the light coral is not readable on white). Primary buttons on coral
 * use ink text, as the brand guidelines require. Motion durations come from the motion tokens
 * (antd's curves stay: its out-quint is the same curve); `reducedMotion` turns antd motion off.
 */
const buildPlicoTheme = (
  resolved: ResolvedTheme,
  algorithm: ThemeConfig["algorithm"],
  reducedMotion: boolean,
): ThemeConfig => {
  const dark = resolved === "dark";
  const darkPreferences =
    dark && getCurrentWebviewWindow().label === WINDOW_LABEL.PREFERENCE;
  const accent = dark ? PLICO_COLORS.coral : PLICO_COLORS.accentLight;

  return {
    algorithm,
    components: {
      Button: {
        primaryColor: dark ? PLICO_COLORS.ink : PLICO_COLORS.white,
      },
      ...(darkPreferences && {
        Modal: {
          colorBgMask: "rgba(0, 0, 0, 0.72)",
        },
      }),
      Switch: {
        handleBg: dark ? PLICO_COLORS.paper : PLICO_COLORS.white,
      },
    },
    token: {
      borderRadius: 8,
      colorBgBase: dark ? PLICO_COLORS.ink : PLICO_COLORS.paper,
      colorBgContainer: dark ? PLICO_COLORS.graphite : PLICO_COLORS.white,
      colorBgElevated: dark ? PLICO_COLORS.slate : PLICO_COLORS.white,
      colorBgLayout: dark ? PLICO_COLORS.ink : PLICO_COLORS.paper,
      colorInfo: accent,
      colorLink: accent,
      colorPrimary: accent,
      colorTextBase: dark ? PLICO_COLORS.paper : PLICO_COLORS.ink,
      fontFamily: PLICO_FONT_FAMILY,
      motion: !reducedMotion,
      motionDurationFast: `${MOTION_MS.press / 1000}s`,
      motionDurationMid: `${MOTION_MS.enter / 1000}s`,
      motionDurationSlow: `${MOTION_MS.shift / 1000}s`,
    },
  };
};

/**
 * Resolves the actual theme from the user setting and the system preference.
 */
const resolveTheme = (mode: SettingsTheme, systemTheme: ResolvedTheme) => {
  if (mode === "dark") return "dark";
  if (mode === "light") return "light";

  return systemTheme;
};

/**
 * Turns the app theme setting into a Tauri native window theme; null means follow the system.
 */
const resolveNativeTheme = (mode: SettingsTheme): NativeTheme => {
  if (mode === "auto") return null;

  return mode;
};

/**
 * Normalizes the window theme Tauri returns to the frontend's light / dark.
 */
const normalizeTauriTheme = (value: ResolvedTheme | null): ResolvedTheme => {
  if (value === "dark") return "dark";

  return "light";
};

/**
 * Syncs the native theme of the current webview window, and in auto mode reads the real system
 * theme back.
 */
const syncTauriWindowTheme = async (
  mode: SettingsTheme,
): Promise<ResolvedTheme | null> => {
  const currentWindow = getCurrentWebviewWindow();
  const nativeTheme = resolveNativeTheme(mode);

  await currentWindow.setTheme(nativeTheme);

  if (nativeTheme !== null) return null;

  return normalizeTauriTheme(await currentWindow.theme());
};

/**
 * Resolves the app theme and keeps system theme changes, the html class and the Ant Design token
 * algorithm in sync.
 */
export const useAppTheme = (mode: SettingsTheme): ThemeConfig => {
  const themeUnlistenRef = useRef<UnlistenFn | null>(null);
  const themeMountedRef = useRef(false);
  const [systemTheme, setSystemTheme] = useState<ResolvedTheme>("light");
  const reducedMotion = usePrefersReducedMotion();
  const resolvedTheme = resolveTheme(mode, systemTheme);
  const algorithm =
    resolvedTheme === "dark" ? theme.darkAlgorithm : theme.defaultAlgorithm;
  const antdTheme = useMemo(() => {
    return buildPlicoTheme(resolvedTheme, algorithm, reducedMotion);
  }, [algorithm, reducedMotion, resolvedTheme]);

  /**
   * Receives Tauri system theme changes, which drive the actual theme in `auto` mode.
   */
  const handleTauriThemeChanged = (event: Event<ResolvedTheme>) => {
    setSystemTheme(event.payload);
  };

  /**
   * Sets up the Tauri theme snapshot and the system theme change listener.
   */
  const initializeTauriThemeListener = async () => {
    try {
      const currentWindow = getCurrentWebviewWindow();
      const currentTheme = await currentWindow.theme();
      const unlisten = await currentWindow.onThemeChanged(
        handleTauriThemeChanged,
      );

      setSystemTheme(normalizeTauriTheme(currentTheme));

      if (!themeMountedRef.current) {
        unlisten();
        return;
      }

      themeUnlistenRef.current = unlisten;
    } catch (error) {
      log.error("tauri theme listener failed", error);
    }
  };

  /**
   * Removes the Tauri system theme change listener.
   */
  const cleanupTauriThemeListener = () => {
    themeMountedRef.current = false;

    if (!themeUnlistenRef.current) return;

    themeUnlistenRef.current();
    themeUnlistenRef.current = null;
  };

  useMount(() => {
    themeMountedRef.current = true;
    void initializeTauriThemeListener();
  });

  useUnmount(cleanupTauriThemeListener);

  useEffect(() => {
    const root = document.documentElement;
    root.classList.toggle("dark", resolvedTheme === "dark");
    root.classList.toggle("light", resolvedTheme === "light");
  }, [resolvedTheme]);

  useEffect(() => {
    let stale = false;

    /**
     * Passes the theme mode from the settings to the Tauri native window, covering non-web parts
     * such as the title bar.
     */
    const syncNativeTheme = async () => {
      try {
        const currentTheme = await syncTauriWindowTheme(mode);

        if (stale || currentTheme === null) return;

        setSystemTheme(currentTheme);
      } catch (error) {
        log.error("tauri native theme sync failed", error);
      }
    };

    void syncNativeTheme();

    return () => {
      stale = true;
    };
  }, [mode]);

  return antdTheme;
};
