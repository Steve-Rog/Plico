import { CAPTURE_KIND_OPTIONS } from "@/constants/captureKinds";
import type { PreferenceTab } from "../../types/preferences";
import { FORMER_PAGE_KEYWORDS } from "../formerPages";

const ACTIONS = FORMER_PAGE_KEYWORDS.actions;

/** Preferences tab "capture": what is saved when something new is copied. */
export const captureTab: PreferenceTab = {
  id: "capture",
  sections: [
    {
      id: "capture",
      settings: [
        {
          control: { type: "switch" },
          id: "capture.text",
          keywords: ["text", "plain", "record"],
          path: ["clipboard", "capture", "text"],
          value: (settings) => {
            return settings.clipboard.capture.text;
          },
        },
        {
          control: { type: "switch" },
          id: "capture.image",
          keywords: ["image", "picture", "thumbnail"],
          path: ["clipboard", "capture", "image"],
          value: (settings) => {
            return settings.clipboard.capture.image;
          },
        },
        {
          control: { type: "switch" },
          id: "capture.files",
          keywords: ["file", "folder", "path"],
          path: ["clipboard", "capture", "files"],
          value: (settings) => {
            return settings.clipboard.capture.files;
          },
        },
      ],
    },
    {
      id: "afterCopy",
      settings: [
        {
          control: { type: "switch" },
          id: "copy.linkPreview",
          keywords: [
            "link",
            "preview",
            "url",
            "network",
            "privacy",
            ...ACTIONS,
          ],
          path: ["clipboard", "linkPreview", "enabled"],
          value: (settings) => {
            return settings.clipboard.linkPreview.enabled;
          },
        },
        {
          control: { type: "switch" },
          id: "copy.ocr",
          keywords: [
            "ocr",
            "text",
            "image",
            "recognize",
            "search",
            "screenshot",
            ...ACTIONS,
          ],
          path: ["clipboard", "ocr", "enabled"],
          value: (settings) => {
            return settings.clipboard.ocr.enabled;
          },
        },
        {
          control: { type: "switch" },
          id: "copy.sound",
          keywords: ["sound", "feedback", "copy", ...ACTIONS],
          path: ["clipboard", "feedback", "copySound"],
          value: (settings) => {
            return settings.clipboard.feedback.copySound;
          },
        },
      ],
    },
    {
      id: "tickets",
      settings: [
        {
          control: { type: "text" },
          id: "tickets.address",
          keywords: ["ticket", "jira", "linear", "issue", "address", "url"],
          path: ["clipboard", "tickets", "address"],
          value: (settings) => {
            return settings.clipboard.tickets.address;
          },
        },
      ],
    },
    {
      advanced: true,
      id: "captureAdvanced",
      settings: [
        {
          control: { type: "switch" },
          id: "capture.html",
          keywords: ["html", "rich text", "format"],
          path: ["clipboard", "capture", "html"],
          value: (settings) => {
            return settings.clipboard.capture.html;
          },
        },
        {
          control: { type: "switch" },
          id: "capture.rtf",
          keywords: ["rtf", "rich text", "format"],
          path: ["clipboard", "capture", "rtf"],
          value: (settings) => {
            return settings.clipboard.capture.rtf;
          },
        },
        {
          control: {
            options: CAPTURE_KIND_OPTIONS,
            type: "sortableTree",
          },
          id: "capture.order",
          keywords: ["priority", "order", "format", "rich text"],
          path: ["clipboard", "capture", "order"],
          value: (settings) => {
            return settings.clipboard.capture.order;
          },
        },
        {
          control: { min: 0, suffixKey: "mb", type: "number" },
          id: "capture.maxTextMb",
          keywords: ["text", "size", "limit", "mb"],
          path: ["clipboard", "capture", "maxTextMb"],
          value: (settings) => {
            return settings.clipboard.capture.maxTextMb;
          },
        },
        {
          control: { min: 0, suffixKey: "mb", type: "number" },
          id: "capture.maxImageMb",
          keywords: ["image", "picture", "size", "limit", "mb"],
          path: ["clipboard", "capture", "maxImageMb"],
          value: (settings) => {
            return settings.clipboard.capture.maxImageMb;
          },
        },
      ],
    },
  ],
};
