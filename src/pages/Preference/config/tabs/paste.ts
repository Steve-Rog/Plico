import type { PreferenceTab } from "../../types/preferences";
import { FORMER_PAGE_KEYWORDS } from "../formerPages";

const ACTIONS = FORMER_PAGE_KEYWORDS.actions;

const CLICK_ACTION_OPTIONS = [
  { value: "disabled" },
  { value: "singleClickPaste" },
  { value: "doubleClickPaste" },
  { value: "singleClickCopy" },
  { value: "doubleClickCopy" },
];

const MIDDLE_CLICK_ACTION_OPTIONS = [
  { value: "disabled" },
  { value: "singleClickPaste" },
  { value: "singleClickPastePlain" },
  { value: "singleClickCopy" },
  { value: "singleClickCopyPlain" },
];

/** Preferences tab "paste": what pasting and copying a card from the history do. */
export const pasteTab: PreferenceTab = {
  id: "paste",
  sections: [
    {
      id: "paste",
      settings: [
        {
          control: {
            options: CLICK_ACTION_OPTIONS,
            type: "clickAction",
          },
          id: "paste.autoPaste",
          keywords: ["paste", "click", "auto", ...ACTIONS],
          path: ["clipboard", "content", "autoPaste"],
          value: (settings) => {
            return settings.clipboard.content.autoPaste;
          },
        },
        {
          control: {
            options: MIDDLE_CLICK_ACTION_OPTIONS,
            type: "segmented",
          },
          id: "paste.middleClick",
          keywords: ["paste", "middle click", "mouse", ...ACTIONS],
          path: ["clipboard", "content", "middleClick"],
          value: (settings) => {
            return settings.clipboard.content.middleClick;
          },
        },
        {
          control: { type: "switch" },
          id: "paste.plainDefault",
          keywords: ["plain", "paste", "format", ...ACTIONS],
          path: ["clipboard", "content", "pastePlain"],
          value: (settings) => {
            return settings.clipboard.content.pastePlain;
          },
        },
        {
          control: { type: "switch" },
          id: "paste.fileMode",
          keywords: ["file", "path", "paste", ...ACTIONS],
          path: ["clipboard", "content", "pasteFilesAsPath"],
          value: (settings) => {
            return settings.clipboard.content.pasteFilesAsPath;
          },
        },
      ],
    },
    {
      id: "copy",
      settings: [
        {
          control: { type: "switch" },
          id: "copy.plainDefault",
          keywords: ["copy", "plain", "format", ...ACTIONS],
          path: ["clipboard", "content", "copyPlain"],
          value: (settings) => {
            return settings.clipboard.content.copyPlain;
          },
        },
        {
          control: { type: "switch" },
          id: "copy.hideWindow",
          keywords: ["copy", "hide", "window", ...ACTIONS],
          path: ["clipboard", "content", "copyThenHideWindow"],
          value: (settings) => {
            return settings.clipboard.content.copyThenHideWindow;
          },
        },
      ],
    },
  ],
};
