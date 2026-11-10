import type { FC, MouseEvent, ReactNode } from "react";
import { useState } from "react";
import { useTranslation } from "react-i18next";
import { useSnapshot } from "valtio";
import { listHistoryApps } from "@/commands";
import AssetImage from "@/components/AssetImage";
import CustomIconButton from "@/components/CustomIconButton";
import Dropdown, {
  type DropdownMenuItem,
  type DropdownMenuItems,
} from "@/components/Dropdown";
import { TYPE_FILTER_OPTIONS } from "@/constants/typeFilters";
import { clipboardViewState } from "@/stores/clipboardView";
import type { ClipboardApp, ClipboardTypeFilter } from "@/types/clipboard";
import { cn } from "@/utils/cn";
import { log } from "@/utils/log";

const TYPE_KEY_PREFIX = "type:";
const APP_KEY_PREFIX = "app:";
const FILTER_TRIGGER: Array<"click"> = ["click"];

/**
 * Removes the last chip, app first, then type. Returns false when no chip was set, so callers
 * can let Backspace fall through.
 */
export const removeLastFilterChip = () => {
  if (clipboardViewState.appFilter !== null) {
    clipboardViewState.appFilter = null;

    return true;
  }

  if (clipboardViewState.category !== null) {
    clipboardViewState.category = null;

    return true;
  }

  return false;
};

interface FilterChipProps {
  icon: ReactNode;
  label: string;
  onRemove: () => void;
}

/**
 * One active filter shown inside the search field, with its own remove button.
 */
const FilterChip: FC<FilterChipProps> = (props) => {
  const { icon, label, onRemove } = props;
  const { t } = useTranslation();

  const handleRemoveClick = (event: MouseEvent<HTMLButtonElement>) => {
    event.stopPropagation();
    onRemove();
  };

  return (
    <span className="inline-flex h-5 shrink-0 items-center gap-1 rounded-full bg-ant-fill-secondary pr-0.5 pl-1.5 text-xs">
      {icon}
      <span className="max-w-24 truncate">{label}</span>
      <button
        aria-label={t("clipboard:filters.remove", { label })}
        className="inline-flex size-4 items-center justify-center rounded-full text-ant-secondary hover:bg-ant-fill"
        onClick={handleRemoveClick}
        type="button"
      >
        <i aria-hidden className="i-lucide:x size-3" />
      </button>
    </span>
  );
};

/**
 * Paste-style filter chips for the search field: the active type and app chips, then the button
 * that opens the Type / App menu. Rendered in the input's prefix.
 */
const FilterChips: FC = () => {
  const { t } = useTranslation();
  const { appFilter, category } = useSnapshot(clipboardViewState);
  const [apps, setApps] = useState<ClipboardApp[]>([]);

  const activeType = TYPE_FILTER_OPTIONS.find((option) => {
    return option.value === category;
  });
  const activeApp = apps.find((app) => {
    return app.name === appFilter;
  });

  const loadApps = async () => {
    try {
      setApps(await listHistoryApps());
    } catch (error) {
      log.error("load history apps for the filter menu failed", error);
    }
  };

  const handleOpenChange = (open: boolean) => {
    if (!open) return;

    void loadApps();
  };

  const handleMenuClick = (info: { key: string }) => {
    const { key } = info;

    if (key.startsWith(TYPE_KEY_PREFIX)) {
      clipboardViewState.category = key.slice(
        TYPE_KEY_PREFIX.length,
      ) as ClipboardTypeFilter;

      return;
    }

    if (key.startsWith(APP_KEY_PREFIX)) {
      clipboardViewState.appFilter = key.slice(APP_KEY_PREFIX.length);
    }
  };

  const clearType = () => {
    clipboardViewState.category = null;
  };

  const clearApp = () => {
    clipboardViewState.appFilter = null;
  };

  const typeItems: DropdownMenuItem[] = TYPE_FILTER_OPTIONS.map((option) => {
    return {
      icon: option.icon,
      key: `${TYPE_KEY_PREFIX}${option.value}`,
      label: t(`clipboard:filters.types.${option.value}`),
    };
  });

  const appItems: DropdownMenuItem[] =
    apps.length > 0
      ? apps.map((app) => {
          return {
            icon: <AssetImage className="size-4" src={app.iconPath} />,
            key: `${APP_KEY_PREFIX}${app.name}`,
            label: app.name,
          };
        })
      : [
          {
            disabled: true,
            key: "app:none",
            label: t("clipboard:filters.noApps"),
          },
        ];

  const menuItems: DropdownMenuItems = [
    {
      children: typeItems,
      key: "types",
      label: t("clipboard:filters.type"),
      type: "group",
    },
    { type: "divider" },
    {
      children: appItems,
      key: "apps",
      label: t("clipboard:filters.app"),
      type: "group",
    },
  ];

  const selectedKeys = [
    category ? `${TYPE_KEY_PREFIX}${category}` : "",
    appFilter ? `${APP_KEY_PREFIX}${appFilter}` : "",
  ].filter(Boolean);

  return (
    <span className="inline-flex min-w-0 shrink-0 items-center gap-1">
      {activeType && (
        <FilterChip
          icon={<i aria-hidden className={cn(activeType.icon, "size-3")} />}
          label={t(`clipboard:filters.types.${activeType.value}`)}
          onRemove={clearType}
        />
      )}
      {appFilter && (
        <FilterChip
          icon={<AssetImage className="size-3" src={activeApp?.iconPath} />}
          label={appFilter}
          onRemove={clearApp}
        />
      )}
      <Dropdown
        menu={{
          items: menuItems,
          onClick: handleMenuClick,
          selectable: true,
          selectedKeys,
        }}
        onOpenChange={handleOpenChange}
        tooltip={t("clipboard:filters.button")}
        trigger={FILTER_TRIGGER}
      >
        <CustomIconButton
          aria-label={t("clipboard:filters.button")}
          icon={<i aria-hidden className="size-3.5 i-lucide:list-filter" />}
          size="small"
          type="text"
        />
      </Dropdown>
    </span>
  );
};

export default FilterChips;
