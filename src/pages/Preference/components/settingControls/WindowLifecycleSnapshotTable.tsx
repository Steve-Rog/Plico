import type { TableColumnsType, TableProps } from "antd";
import { Table, Tooltip } from "antd";
import type { TFunction } from "i18next";
import type { FC } from "react";
import { useTranslation } from "react-i18next";
import type { WindowLifecyclePhase, WindowLifecycleSnapshot } from "@/commands";
import { WINDOW_LABEL } from "@/constants/windows";

const WINDOW_LIFECYCLE_I18N_PREFIX =
  "schema.settings.diagnostics.windowLifecycle";
const WINDOW_LIFECYCLE_DURATION_PART_LIMIT = 2;
const WINDOW_LIFECYCLE_DURATION_UNITS = [
  { key: "days", seconds: 86_400 },
  { key: "hours", seconds: 3_600 },
  { key: "minutes", seconds: 60 },
  { key: "seconds", seconds: 1 },
] as const;
const WINDOW_LIFECYCLE_PHASE_LABEL_KEYS: Record<WindowLifecyclePhase, string> =
  {
    created: `${WINDOW_LIFECYCLE_I18N_PREFIX}.phases.created`,
    destroyed: `${WINDOW_LIFECYCLE_I18N_PREFIX}.phases.destroyed`,
    destroyPending: `${WINDOW_LIFECYCLE_I18N_PREFIX}.phases.destroyPending`,
    dormant: `${WINDOW_LIFECYCLE_I18N_PREFIX}.phases.dormant`,
    hiddenWarm: `${WINDOW_LIFECYCLE_I18N_PREFIX}.phases.hiddenWarm`,
    notCreated: `${WINDOW_LIFECYCLE_I18N_PREFIX}.phases.notCreated`,
    ready: `${WINDOW_LIFECYCLE_I18N_PREFIX}.phases.ready`,
    visible: `${WINDOW_LIFECYCLE_I18N_PREFIX}.phases.visible`,
  };
const WINDOW_LIFECYCLE_WINDOW_LABEL_KEYS: Record<string, string> = {
  [WINDOW_LABEL.CONTEXT_MENU]: `${WINDOW_LIFECYCLE_I18N_PREFIX}.windows.contextMenu`,
  [WINDOW_LABEL.CONTEXT_SUBMENU]: `${WINDOW_LIFECYCLE_I18N_PREFIX}.windows.contextSubmenu`,
  [WINDOW_LABEL.CLIPBOARD]: `${WINDOW_LIFECYCLE_I18N_PREFIX}.windows.clipboard`,
  [WINDOW_LABEL.ONBOARDING]: `${WINDOW_LIFECYCLE_I18N_PREFIX}.windows.onboarding`,
  [WINDOW_LABEL.PREFERENCE]: `${WINDOW_LIFECYCLE_I18N_PREFIX}.windows.preference`,
  [WINDOW_LABEL.PREVIEW]: `${WINDOW_LIFECYCLE_I18N_PREFIX}.windows.preview`,
};

interface WindowLifecycleSnapshotTableProps {
  rows: WindowLifecycleSnapshot[];
}

/**
 * Renders the window lifecycle debug snapshot.
 */
const WindowLifecycleSnapshotTable: FC<WindowLifecycleSnapshotTableProps> = (
  props,
) => {
  const { t } = useTranslation("preferences");
  const { rows } = props;
  const columns: TableColumnsType<WindowLifecycleSnapshot> = [
    {
      dataIndex: "label",
      ellipsis: true,
      key: "label",
      render: (_value, row) => {
        return formatLifecycleWindowLabel(t, row.label);
      },
      title: t("schema.settings.diagnostics.windowLifecycle.columns.label"),
    },
    {
      dataIndex: "phase",
      ellipsis: true,
      key: "phase",
      render: (_value, row) => {
        return formatLifecyclePhase(t, row.phase);
      },
      title: t("schema.settings.diagnostics.windowLifecycle.columns.phase"),
    },
    {
      dataIndex: "generation",
      key: "generation",
      title: (
        <span className="inline-flex items-center gap-1 whitespace-nowrap">
          {t("schema.settings.diagnostics.windowLifecycle.columns.generation")}
          <Tooltip
            title={t(
              "schema.settings.diagnostics.windowLifecycle.generationHint",
            )}
          >
            <i
              aria-hidden="true"
              className="i-lucide:circle-help shrink-0 text-ant-tertiary"
            />
          </Tooltip>
        </span>
      ),
    },
    {
      key: "locks",
      render: (_value, row) => {
        return `${row.dirtyOwnerCount}/${row.keepaliveCount}`;
      },
      title: (
        <span className="inline-flex items-center gap-1 whitespace-nowrap">
          {t("schema.settings.diagnostics.windowLifecycle.columns.locks")}
          <Tooltip
            title={t("schema.settings.diagnostics.windowLifecycle.locksHint")}
          >
            <i
              aria-hidden="true"
              className="i-lucide:circle-help shrink-0 text-ant-tertiary"
            />
          </Tooltip>
        </span>
      ),
    },
    {
      ellipsis: true,
      key: "timing",
      render: (_value, row) => {
        return formatLifecycleTiming(t, row);
      },
      title: t("schema.settings.diagnostics.windowLifecycle.columns.timing"),
    },
  ];
  const tableLocale = {
    emptyText: t("schema.settings.diagnostics.windowLifecycle.empty"),
  } satisfies TableProps<WindowLifecycleSnapshot>["locale"];
  const tableScroll = {
    x: "max-content",
  } satisfies TableProps<WindowLifecycleSnapshot>["scroll"];

  return (
    <Table
      bordered
      columns={columns}
      dataSource={rows}
      locale={tableLocale}
      pagination={false}
      rowKey="label"
      scroll={tableScroll}
      size="small"
    />
  );
};

/**
 * Turns an internal window label into a diagnostics name in the current language; unknown
 * labels stay as they are, for debugging.
 */
function formatLifecycleWindowLabel(
  t: TFunction<"preferences">,
  label: string,
) {
  const key = WINDOW_LIFECYCLE_WINDOW_LABEL_KEYS[label];
  if (!key) return label;

  return t(key);
}

/**
 * Turns a Rust lifecycle phase into diagnostics text in the current language.
 */
function formatLifecyclePhase(
  t: TFunction<"preferences">,
  phase: WindowLifecyclePhase,
) {
  return t(WINDOW_LIFECYCLE_PHASE_LABEL_KEYS[phase]);
}

/**
 * Shortens a duration in milliseconds to localized text with at most two units.
 */
function formatLifecycleDuration(
  t: TFunction<"preferences">,
  durationMs: number,
) {
  let remainingSeconds = Math.max(0, Math.round(durationMs / 1000));
  const parts: string[] = [];

  for (const unit of WINDOW_LIFECYCLE_DURATION_UNITS) {
    const value = Math.floor(remainingSeconds / unit.seconds);
    if (value === 0 && parts.length > 0) {
      continue;
    }

    if (value === 0 && unit.key !== "seconds") {
      continue;
    }

    parts.push(
      t(`${WINDOW_LIFECYCLE_I18N_PREFIX}.durationUnits.${unit.key}`, {
        count: value,
      }),
    );
    remainingSeconds -= value * unit.seconds;

    if (parts.length >= WINDOW_LIFECYCLE_DURATION_PART_LIMIT) break;
  }

  return parts.join(t(`${WINDOW_LIFECYCLE_I18N_PREFIX}.durationSeparator`));
}

/**
 * Formats the lifecycle debug timing info.
 */
function formatLifecycleTiming(
  t: TFunction<"preferences">,
  row: WindowLifecycleSnapshot,
) {
  if (row.hiddenForMs !== null) {
    return t("schema.settings.diagnostics.windowLifecycle.hiddenFor", {
      duration: formatLifecycleDuration(t, row.hiddenForMs),
    });
  }

  return t("schema.settings.diagnostics.windowLifecycle.lastActive", {
    duration: formatLifecycleDuration(t, row.lastActiveAgoMs),
  });
}

export default WindowLifecycleSnapshotTable;
