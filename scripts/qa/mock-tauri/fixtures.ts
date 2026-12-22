/**
 * Fake data for the mocked-Tauri preview: one card of every type, a few pinboards and apps.
 * Images are inline SVG data URLs, so nothing outside this folder is read.
 */
import type {
  ClipboardGroupRecord,
  ClipboardItem,
} from "../../../src/types/clipboard";

const svg = (body: string, w = 64, h = 64) => {
  const markup = `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}" viewBox="0 0 ${w} ${h}">${body}</svg>`;

  return `data:image/svg+xml;utf8,${encodeURIComponent(markup)}`;
};

const appIcon = (from: string, to: string, glyph: string) => {
  return svg(
    `<defs><linearGradient id="g" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${from}"/><stop offset="1" stop-color="${to}"/></linearGradient></defs><rect x="4" y="4" width="56" height="56" rx="13" fill="url(#g)"/><text x="32" y="42" font-family="-apple-system,Helvetica" font-size="26" font-weight="700" fill="#fff" text-anchor="middle">${glyph}</text>`,
  );
};

const APPS = {
  code: {
    icon: appIcon("#3AA0F0", "#1666C5", "{}"),
    name: "Visual Studio Code",
  },
  figma: { icon: appIcon("#A259FF", "#F24E1E", "F"), name: "Figma" },
  finder: { icon: appIcon("#7CC7FF", "#2C7BE5", "F"), name: "Finder" },
  notes: { icon: appIcon("#FFE27A", "#F5B700", "N"), name: "Note" },
  preview: { icon: appIcon("#9AD0FF", "#3A7BD5", "P"), name: "Anteprima" },
  safari: { icon: appIcon("#5AC8FA", "#0A84FF", "S"), name: "Safari" },
  slack: { icon: appIcon("#E01E5A", "#4A154B", "#"), name: "Slack" },
};

const PHOTO = svg(
  `<defs><linearGradient id="s" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#F7B267"/><stop offset=".55" stop-color="#F4845F"/><stop offset="1" stop-color="#6D597A"/></linearGradient></defs><rect width="800" height="520" fill="url(#s)"/><circle cx="560" cy="250" r="70" fill="#FFE8A3" opacity=".9"/><path d="M0 400 L180 260 L330 380 L470 290 L800 470 L800 520 L0 520 Z" fill="#355070"/><path d="M0 450 L250 350 L520 460 L800 400 L800 520 L0 520 Z" fill="#22344F"/>`,
  800,
  520,
);

const LINK_IMAGE = svg(
  `<rect width="1200" height="630" fill="#101418"/><circle cx="980" cy="120" r="260" fill="#FF9563" opacity=".35"/><text x="80" y="330" font-family="-apple-system,Helvetica" font-size="96" font-weight="800" fill="#fff">Tauri 2.0</text><text x="80" y="420" font-family="-apple-system,Helvetica" font-size="40" fill="#9aa">Build smaller, faster apps</text>`,
  1200,
  630,
);

const FILE_ICON = svg(
  `<path d="M14 4h26l12 12v42a2 2 0 0 1-2 2H14a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2z" fill="#fff" stroke="#c7c7cc"/><path d="M40 4v12h12" fill="#e5e5ea"/><rect x="18" y="40" width="28" height="10" rx="2" fill="#E5534B"/><text x="32" y="48" font-family="Helvetica" font-size="8" font-weight="700" fill="#fff" text-anchor="middle">PDF</text>`,
);

const FOLDER_ICON = svg(
  `<path d="M6 14a4 4 0 0 1 4-4h14l6 6h24a4 4 0 0 1 4 4v30a4 4 0 0 1-4 4H10a4 4 0 0 1-4-4z" fill="#5AB0F7"/><path d="M6 22h52v28a4 4 0 0 1-4 4H10a4 4 0 0 1-4-4z" fill="#7CC4FF"/>`,
);

const minutesAgo = (minutes: number) => {
  return new Date(Date.now() - minutes * 60_000).toISOString();
};

const base = (
  id: string,
  app: keyof typeof APPS,
  copied: number | Date,
): Omit<ClipboardItem, "kind" | "subKind" | "content"> => {
  const at =
    typeof copied === "number" ? minutesAgo(copied) : copied.toISOString();

  return {
    availableActions: [
      "paste",
      "pasteAsPlainText",
      "pasteAs",
      "copy",
      "toggleFavorite",
      "togglePinned",
      "moveToGroup",
      "editNote",
      "delete",
    ],
    contentHash: id,
    createdAt: at,
    displayCreatedAt: at.slice(11, 16),
    fileTypes: null,
    groupId: null,
    height: null,
    id,
    isFavorite: false,
    isPinned: false,
    isSensitive: false,
    note: null,
    platform: "macos",
    searchText: null,
    size: null,
    sourceAppIconPath: APPS[app].icon,
    sourceAppId: app,
    sourceAppName: APPS[app].name,
    sourceDeviceId: null,
    sourceDeviceName: null,
    summary: null,
    updatedAt: at,
    useCount: 1,
    width: null,
  };
};

/**
 * Places mock cards at noon on an earlier local calendar day.
 */
const daysAgo = (days: number) => {
  const today = new Date();
  return new Date(
    today.getFullYear(),
    today.getMonth(),
    today.getDate() - days,
    12,
  );
};

/**
 * Source of a card received from another device: its name, no app.
 */
const receivedFrom = (name: string) => {
  return {
    sourceAppIconPath: void 0,
    sourceAppId: null,
    sourceAppName: void 0,
    sourceDeviceId: "ab".repeat(32),
    sourceDeviceName: name,
  };
};

/**
 * Source of a card whose app is known but has no icon file.
 */
const appWithoutIcon = (name: string) => {
  return { sourceAppIconPath: void 0, sourceAppId: name, sourceAppName: name };
};

/**
 * Source of a card whose app icon file no longer loads (the header falls back to the tile).
 */
const appWithBrokenIcon = (name: string) => {
  return {
    sourceAppIconPath: "/__mock-missing__/app-icon.png",
    sourceAppId: name,
    sourceAppName: name,
  };
};

/** Source of a card with neither an app nor a device. */
const UNKNOWN_SOURCE = {
  sourceAppIconPath: void 0,
  sourceAppId: null,
  sourceAppName: void 0,
};

const CODE = `export const useShelfMotion = (ref: RefObject<HTMLDivElement>) => {
  const open = () => {
    ref.current?.animate(
      [{ opacity: 0 }, { opacity: 1 }],
      { duration: 180, easing: "cubic-bezier(.2,.8,.2,1)" },
    );
  };

  return { open };
};`;

const LONG_TEXT =
  "Ciao Marta, ecco le note di oggi.\nIl rilascio slitta a giovedì.\nRivediamo il design martedì.\nLa bozza è pronta.\nServe il via libera del team legale.\nAggiorniamo il calendario.\nAvvisiamo il gruppo.\nFammi sapere se ti torna tutto.";

export const ITEMS: ClipboardItem[] = [
  {
    ...base("short", "notes", 1),
    content: "",
    isPinned: true,
    kind: "text",
    size: 17,
    subKind: null,
    summary: "Grazie, a\ndomani!",
  },
  {
    ...base("ticket", "slack", 1),
    content: "",
    kind: "text",
    subKind: null,
    summary: "SK-2342",
  },
  {
    ...base("ticketTitle", "safari", 1),
    content: "",
    kind: "text",
    subKind: null,
    summary: "OPS-87: Aggiornare il certificato del server di prova",
  },
  {
    ...base("ticketBranch", "code", 1),
    content: "",
    kind: "text",
    subKind: null,
    summary: "feature/WEB-1509-nuova-home-page-con-ricerca",
  },
  {
    ...base("received", "notes", 1),
    ...receivedFrom("PC-Studio"),
    content: "",
    kind: "text",
    size: 82,
    subKind: null,
    summary:
      "Riunione spostata a giovedì alle 15, sala grande. Porta il preventivo aggiornato.",
  },
  {
    ...base("receivedLink", "notes", 2),
    ...receivedFrom("Postazione dimostrativa del laboratorio al secondo piano"),
    content:
      "https://example.com/vendita-case/citta/centro/liberta-stazione-monumento",
    kind: "text",
    size: 30,
    subKind: "url",
    summary:
      "https://example.com/vendita-case/citta/centro/liberta-stazione-monumento",
    useCount: 12,
  },
  {
    ...base("linkWithFavicon", "safari", 2),
    content: "https://example.com/guide/start?lang=it",
    kind: "text",
    linkPreview: {
      iconPath: appIcon("#4357AD", "#283267", "D"),
      imagePath: null,
      siteName: null,
      title: "Guida al progetto",
    },
    subKind: "url",
    summary: "https://example.com/guide/start?lang=it",
    useCount: 40,
  },
  {
    ...base("noIcon", "notes", 5),
    ...appWithoutIcon("Terminale"),
    content: "",
    kind: "text",
    size: 21,
    subKind: "path",
    summary: "/Users/me/Progetti/plico",
    // Last used almost a month ago: the mock settings delete it soon, so it is faded.
    updatedAt: daysAgo(29).toISOString(),
  },
  {
    ...base("brokenIcon", "notes", 2),
    ...appWithBrokenIcon("Mail"),
    content: "",
    kind: "text",
    size: 19,
    subKind: "email",
    summary: "luca.bianchi@example.com",
  },
  {
    ...base("genericEmail", "slack", 3),
    content: "info@azienda.example",
    kind: "text",
    subKind: "email",
    summary: "info@azienda.example",
  },
  {
    ...base("longEmail", "slack", 3),
    content: "alessandra.costantini-ferraresi@studio-legale.example",
    kind: "text",
    subKind: "email",
    summary: "alessandra.costantini-ferraresi@studio-legale.example",
  },
  {
    ...base("folderPath", "notes", 3),
    content: "/Users/me/Progetti/plico",
    kind: "text",
    subKind: "path",
    summary: "/Users/me/Progetti/plico",
  },
  {
    ...base("filePath", "notes", 3),
    content:
      "/Users/me/Progetti/clienti/archivio-2026/plico/src-tauri/src/lib.rs",
    kind: "text",
    subKind: "path",
    summary:
      "/Users/me/Progetti/clienti/archivio-2026/plico/src-tauri/src/lib.rs",
  },
  {
    ...base("windowsPath", "notes", 3),
    content: "C:\\Demo\\Project\\report.pdf",
    kind: "text",
    subKind: "path",
    summary: "C:\\Demo\\Project\\report.pdf",
  },
  {
    ...base("unknown", "notes", 3),
    ...UNKNOWN_SOURCE,
    content: "",
    kind: "text",
    size: 26,
    subKind: null,
    summary: "Testo copiato senza un'app nota",
  },
  {
    ...base("unnamedApp", "notes", 3),
    content: "",
    kind: "text",
    sourceAppIconPath: void 0,
    sourceAppId: "com.example.unnamed",
    sourceAppName: void 0,
    subKind: null,
    summary: "Testo copiato da un'app senza nome",
  },
  {
    ...base("link", "safari", 3),
    content: "https://v2.tauri.app/blog/tauri-20/",
    kind: "text",
    linkPreview: {
      iconPath: APPS.safari.icon,
      imagePath: LINK_IMAGE,
      siteName: "Un sito dal nome lungo che arriva in fondo alla scheda",
      title: "Tauri 2.0 Stable Release",
    },
    size: 35,
    subKind: "url",
    summary: "https://v2.tauri.app/blog/tauri-20/",
  },
  {
    ...base("image", "preview", 6),
    content: "image.png",
    height: 1040,
    imageThumbnailPath: PHOTO,
    kind: "image",
    size: 1_830_000,
    subKind: null,
    width: 1600,
  },
  {
    ...base("long", "slack", 12),
    content: "",
    groupIds: "work",
    kind: "text",
    note: "Note della riunione di progetto da girare a Luca dopo la revisione",
    size: LONG_TEXT.length,
    subKind: null,
    summary: LONG_TEXT,
  },
  {
    ...base("largeText", "slack", 13),
    content: "",
    kind: "text",
    subKind: null,
    summary: "Pranzo alle 13 da Mario? Prenoto io 🍝",
  },
  {
    ...base("emoji", "slack", 14),
    content: "",
    kind: "text",
    subKind: null,
    summary: "🎉🎉",
  },
  {
    ...base("number", "notes", 15),
    content: "",
    kind: "text",
    subKind: null,
    summary: "482913",
  },
  {
    // Copied from a web page, as most real IBANs are.
    ...base("iban", "safari", 16),
    content: "",
    kind: "text",
    subKind: "html",
    summary: "IT60X0542811101000000123456",
  },
  {
    ...base("phone", "notes", 17),
    content: "",
    kind: "text",
    subKind: null,
    summary: "+1 (202) 555-0147",
  },
  {
    ...base("date", "notes", 18),
    content: "",
    kind: "text",
    subKind: null,
    // Three days from today, so the card reads "tra 3 giorni".
    summary: `${daysAgo(-3).toLocaleDateString("sv-SE")} 14:30`,
  },
  {
    ...base("amount", "safari", 19),
    content: "",
    kind: "text",
    subKind: "html",
    summary: "€ 1.240,50",
  },
  {
    ...base("calc", "notes", 20),
    content: "",
    kind: "text",
    subKind: null,
    summary: "(1240 + 360) × 0,22",
  },
  {
    // Copied from a spreadsheet: the plain text is tab-separated.
    ...base("table", "notes", 21),
    content: "",
    kind: "text",
    subKind: "html",
    summary:
      "Prodotto\tQuantità\tPrezzo\tTotale\nQuaderno\t3\t2,50\t7,50\nMatite\t12\t0,80\t9,60\nZaino\t1\t34,00\t34,00\nGomma\t2\t0,60\t1,20",
  },
  {
    ...base("color", "figma", 30),
    colorPreview: "#FF9563",
    content: "#FF9563",
    kind: "text",
    size: 7,
    subKind: "color",
    summary: "#FF9563",
  },
  {
    ...base("translucentColor", "figma", 26),
    colorPreview: "rgba(32, 33, 38, 0.5)",
    content: "rgba(32, 33, 38, 0.5)",
    kind: "text",
    subKind: "color",
    summary: "rgba(32, 33, 38, 0.5)",
  },
  {
    ...base("darkColor", "figma", 27),
    colorPreview: "#1B2A4E",
    content: "#1B2A4E",
    kind: "text",
    subKind: "color",
    summary: "#1B2A4E",
  },
  {
    ...base("gradient", "figma", 28),
    colorPreview: "linear-gradient(120deg, #1B2A4E, #FF9563)",
    content: "linear-gradient(120deg, #1B2A4E, #FF9563)",
    kind: "text",
    subKind: "color",
    summary: "linear-gradient(120deg, #1B2A4E, #FF9563)",
  },
  {
    ...base("code", "code", 40),
    codeLanguageName: "TypeScript",
    codeLines: CODE.split("\n").map((line) => {
      return line.replace(/</g, "&lt;").replace(/>/g, "&gt;");
    }),
    content: "",
    groupIds: "work,snippets",
    kind: "text",
    size: CODE.length,
    subKind: null,
    summary: CODE,
  },
  {
    ...base("files", "finder", 70),
    content: "/Users/me/Documents/Contratto.pdf,/Users/me/Documents/Foto",
    fileEntries: [
      {
        exists: true,
        iconPath: FILE_ICON,
        isDir: false,
        isImage: false,
        name: "Contratto firmato 2026.pdf",
        path: "/Users/me/Documents/Contratto.pdf",
      },
      {
        exists: true,
        iconPath: FOLDER_ICON,
        isDir: true,
        isImage: false,
        name: "Foto vacanze",
        path: "/Users/me/Documents/Foto",
      },
    ],
    filesPreviewKind: "list",
    kind: "files",
    size: 2_400_000,
    subKind: null,
  },
  {
    ...base("singleFile", "finder", 71),
    content:
      "/Users/me/Documents/Relazione trimestrale vendite e marketing 2026 finale.pdf",
    fileEntries: [
      {
        exists: true,
        iconPath: FILE_ICON,
        isDir: false,
        isImage: false,
        name: "Relazione trimestrale vendite e marketing 2026 finale.pdf",
        path: "/Users/me/Documents/Relazione trimestrale vendite e marketing 2026 finale.pdf",
      },
    ],
    filesPreviewKind: "list",
    kind: "files",
    subKind: null,
  },
  {
    ...base("missingFile", "finder", 72),
    content: "/Users/me/Documents/Archivio.pdf",
    fileEntries: [
      {
        exists: false,
        iconPath: FILE_ICON,
        isDir: false,
        isImage: false,
        name: "Archivio.pdf",
        path: "/Users/me/Documents/Archivio.pdf",
      },
    ],
    filesPreviewKind: "list",
    kind: "files",
    subKind: null,
  },
  {
    ...base("email", "slack", 95),
    content: "",
    kind: "text",
    size: 22,
    subKind: "email",
    summary: "marta.rossi@example.com",
  },
  {
    ...base("html", "safari", 200),
    content: "",
    isFavorite: true,
    kind: "text",
    size: 120,
    subKind: "html",
    summary:
      "Il Design System di Plico usa un ritmo di 4 px, raggi coerenti e colori per tipo di contenuto.",
  },
  {
    ...base("secret", "notes", 300),
    content: "",
    isSensitive: true,
    kind: "text",
    size: 24,
    subKind: null,
    summary: "••••••••••••••••••••••••",
  },
  ...[1, 3, 10, 40, 400].map((days): ClipboardItem => {
    const summary = `Appunto di esempio · ${days} g`;

    return {
      ...base(`timeline-${days}`, "notes", daysAgo(days)),
      content: summary,
      kind: "text",
      size: summary.length,
      subKind: null,
      summary,
    };
  }),
];

export const GROUPS: ClipboardGroupRecord[] = [
  {
    color: "#4F5BD5",
    createdAt: minutesAgo(9000),
    icon: "",
    id: "work",
    isHidden: false,
    name: "Lavoro",
    sortOrder: 0,
    updatedAt: minutesAgo(9000),
  },
  {
    color: "#2F7D3A",
    createdAt: minutesAgo(9000),
    icon: "",
    id: "snippets",
    isHidden: false,
    name: "Snippet",
    sortOrder: 1,
    updatedAt: minutesAgo(9000),
  },
  {
    color: "#C0386B",
    createdAt: minutesAgo(9000),
    icon: "",
    id: "ideas",
    isHidden: false,
    name: "Idee",
    sortOrder: 2,
    updatedAt: minutesAgo(9000),
  },
];

export const HISTORY_APPS = Object.entries(APPS).map(([id, app]) => {
  return {
    createdAt: minutesAgo(9000),
    iconFile: null,
    iconPath: app.icon,
    id,
    name: app.name,
    platform: "macos",
    ruleMatchKey: id,
    updatedAt: minutesAgo(9000),
  };
});

export const PREVIEW_IMAGE = PHOTO;
export const LONG_TEXT_FULL = LONG_TEXT;
export const CODE_FULL = CODE;
