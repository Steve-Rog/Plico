# Changelog

All notable changes to Plico are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and versions follow
[Semantic Versioning](https://semver.org/).

## [Unreleased]

## [1.7.3] - 2026-12-23

### Fixed

- Windows: the panel under the tray icon no longer shows a scrollbar and square corners on the right,
  and has the same blurred glass, rounded corners and shadow as the shelf.

## [1.7.2] - 2026-12-23

### Added

- A panel under the menu bar icon (on Windows, right-click the tray icon): pause saving for 15
  minutes, an hour, until tomorrow or without a limit; switch the Paste Stack, pasting without
  styles, the copy sound and automatic sending to your paired devices; install an update. The old
  menu is still there on the Mac with a right click.

### Changed

- Preferences: each page now shows all its settings in titled groups, without tabs inside the page.
  Privacy (sensitive content, ignored apps) and Pinboards have their own pages, and the side bar is
  more compact.
- Preferences: the theme is picked from small pictures; how long and how many items to keep have
  ready-made choices ("1 month", "Forever", "No limit") instead of `0`; the left click is set in two
  steps (click or double-click, paste or copy); deleting has one choice per kind of card: don't
  delete, ask first, delete at once.
- Preferences: technical settings (formatted text, size limits, cleanup interval, memory) are in an
  "Advanced" group, closed until you open it or search for one; descriptions are shorter.
- Preferences, Shortcuts: keys look like keys, the long list is split by use in two columns, and
  the keys you can change are colored.
- Preferences, Devices: each paired device has its own card, with who it is and what goes in each
  direction.
- Preferences, Privacy: ignored apps are a plain list; a search field adds one, ✕ removes it.

### Fixed

- Ignored apps that Plico had not seen yet, such as Keychain Access and Passwords, which it ignores
  from the start, were missing from the list, and changing the list removed them.
- A history length saved in weeks or months showed as days in Preferences, and leaving the field
  shortened it to that many days.

## [1.7.1] - 2026-12-22

### Changed

- More credentials are recognized as sensitive: keys of about 30 more services (Google, Slack,
  Telegram, Notion, Figma, Shopify…), names with a prefix such as `OPENAI_API_KEY=…`, passwords
  inside addresses such as `postgres://user:password@host` or next to their name, `Authorization`
  headers and webhook addresses.
- Moving between the cards and scrolling the shelf take less work: only the cards that change are
  drawn again.

### Fixed

- Shop links with tracking data, such as Amazon search results, are no longer taken for tokens.
  Cards already masked for this reason are uncovered once, at the first launch.
- Code and documentation that only name a key (`api_key = settings.api_key`, `your-api-key-here`)
  are no longer taken for one.

## [1.7.0] - 2026-12-22

### Changed

- The QR code of a link has a softer look, with rounded shapes, on the card and when pasted.
- Enter on the QR code side of a link card pastes the QR code as a large PNG image, no longer the link.
  To paste the link, turn the card back first. The image is not added to the history.

## [1.6.1] - 2026-12-22

### Fixed

- The QR button of a link card no longer covers the end of a long address.
- The sheets under an often used card no longer show through it.

## [1.6.0] - 2026-12-22

### Added

- Ticket numbers such as `SK-2342` get their own card: the project in a color that is always the
  same, the number large, and the title or branch name they were copied with.
- ⌥/Alt+Enter or ⌥/Alt+←/→ turns the selected card to show what "Paste As" would paste: ←/→ go
  through the formats, starting from the last one used, Enter pastes the one shown, and Esc turns the
  card back. A masked sensitive card stays readable while it turns if you were holding Space;
  otherwise Space uncovers it, until it turns back.
- Masked sensitive cards are covered by drifting dust, the same for every secret, so it does not tell
  how long the text is. Hold Space or the card's eye button to read the text; let go to cover it.
- A link card turns to its QR code, to open the link on a phone: it is the last side of the turned
  card, or the card's QR button. The code is made on this computer.
- Selecting several cards gathers them in a fan, in the order Enter pastes them.
- Cards used often lie on a small pile of sheets, and cards close to being deleted by the "keep
  history" time fade.
- Overview: pinch on the trackpad, press ⌘/Ctrl+↑ or use the grid button to see the whole history as
  small cards grouped by day. Arrows move, Enter or a click goes to that card, Esc goes back.
- Tickets open in Jira or Linear, from the card's menu or with ⌘/Ctrl+O, once their address is set in
  Preferences → Capture.

### Changed

- ⌥/Alt+Enter no longer opens the list of "Paste As" formats for one card; the list stays in the
  card's menu, and still opens for several selected cards.

### Fixed

- Ticket numbers and branch names that start with `SK-` are no longer taken for secret keys.
- The first card of a time group no longer sits a few pixels lower than the others.

## [1.5.4] - 2026-12-20

### Fixed

- The macOS shelf keeps keyboard focus when its opening slide starts.

## [1.5.3] - 2026-12-20

### Changed

- Paste Stack rows show the same content details as shelf cards, with a badge for the source app.
- The text editor uses the same native glass as Paste Stack on macOS.

### Fixed

- The shelf waits for its opening cards to render before starting the native slide.

## [1.5.2] - 2026-12-20

### Added

- The shelf groups cards by time (Just now, Yesterday, Last week…). The current group's label
  stays at the left edge while scrolling.
- Scrolling the shelf fast, or jumping with Home, End, Page Up, or Page Down, shows the time
  group of the card in the middle.
- Shelf cards recognize dates, amounts, calculations, and tables: a date shows its weekday and
  how many days away it is, an amount its currency, a calculation its result, and spreadsheet
  rows a small table.
- A pasted card lifts slightly as the shelf slides away, and a card received from another device
  glows once. On macOS, moving the pointer across cards gives a soft tick on a Force Touch
  trackpad.

### Changed

- Shelf headers show the source or a custom title. Footers show metadata specific to the
  content, and the preview shows the exact copy time.
- Shelf text scales with the length of the preview. Emoji, numeric codes, IBANs, and phone
  numbers have dedicated layouts.
- Email, color, path, link, and single-file cards show details specific to their content,
  including contact initials, named color swatches, and file names.

### Fixed

- Sensitive shelf cards no longer display a character count.

## [1.5.1] - 2026-12-18

### Added

- Preferences can send new text copies automatically to selected paired devices on the local
  network. The switch is off by default for each device.

### Changed

- HTML and RTF cards share the same formatted text label. Retention units use lowercase.

### Fixed

- The pairing dialog grows downward when search feedback appears. Dark Preferences dialogs
  dim the background more clearly.
- macOS: LAN sharing finds other devices again by itself when Plico started while macOS was
  still blocking the local network, for example right after an update. Before, sending stayed
  "offline" until Plico was restarted.

## [1.5.0] - 2026-12-18

### Added

- "Paste As" gets seven more forms, for text that is not code, links and images:
  - single line: line breaks become spaces, for text copied from a PDF;
  - clean text: no surplus spaces, at most one blank line in a row;
  - UPPERCASE, lowercase and sentence case (a capital letter at the start of each sentence; names
    and acronyms stay as they are, text all in capitals becomes small first);
  - clean link: without tracking parameters such as `utm_source` or `fbclid`. Only names from a
    fixed list are removed, signed links are left alone and nothing is looked up online;
  - text of the image: the text Plico already recognized in an image, as "Copy Text" does.

  Each form shows only when it changes something. With several cards selected they are converted
  together; the history keeps the originals.
- ⌘←/→ on macOS and Ctrl+←/→ on Windows switch to the previous or next tab: History, Favorites,
  then each pinboard in the order of the bar, around at the end. Tab / Shift+Tab do the same, now
  including History and Favorites. Holding the keys moves one tab only. With text in the search
  box, ⌘←/→ on macOS still move the cursor in the text.
- The menu of the Plico icon (taskbar on Windows, menu bar on macOS) has a "Website" entry.
- Preferences › General › About links to Plico's website (the Italian page when Plico is in
  Italian) and to the source code on GitHub.

### Changed

- The bar shows one view at a time: History, Favorites or one pinboard, whether you click or use
  the keys. Choosing a pinboard leaves Favorites and choosing Favorites leaves the pinboard; the
  type, app and date filters and the search text stay. ⌘/Ctrl+Q goes from Favorites back to
  History and from anywhere else to Favorites.
- "Paste As" lists the code forms (colored code, code block, inline code, …) last. Text that is
  not code shows its own forms first; code has none of those, so its menu is the same as before.
- ⌥/Alt+Enter on an image with recognized text opens the "Paste As" forms, as it does on text.
  Other images and files are still pasted at once.
- The letter K can now be assigned to a shortcut in Preferences › Shortcuts.
- On Windows the cards are on the bar as soon as it opens, instead of entering one after another.
- A card whose app has no icon, or whose icon file no longer loads, shows a tile in the card's
  color with the content type's symbol, instead of an empty or broken icon. Cards from an unknown
  source show the same tile instead of the Plico logo.
- Scrolling with the mouse wheel moves at the same speed on 120 and 144 Hz screens as on 60 Hz.
- The ring around the selected card scrolls together with the cards, is already in place when the
  bar opens, and slides to the next card in the same time however far it goes.
- Menus, switches and dialogs stop animating when the system asks for reduced motion, also when
  the setting changes while Plico is running.
- The highlight of the selected tab slides to the next one when you switch, by click or by key.
  Tabs are round and all the same height, and shrink a little while pressed.
- Switching tab, filter or search keeps the current cards on screen until the new ones arrive
  (they no longer react meanwhile); after a tab or filter change the new ones fade in. The loading
  placeholders appear only when the answer takes longer than 150 ms.
- Cards move when the list changes: a deleted card fades out in place while the others slide over,
  a new copy, an undone delete or a pinned card slides in among them, and a card pressed with the
  mouse shrinks a little. The ring travels with a selected card that moves. Scrolling, searching,
  switching tab and opening the bar do not animate the cards; with reduced motion the cards only
  fade.
- The preview grows out of the end of its connecting line and closes a little faster; moving to
  another card cross-fades the content in place instead of sliding it.
- Paste Stack rows slide to their new place when one is pasted or removed and when the order is
  reversed.
- Pictures on image, file and link cards fade in when they take a moment to load; pictures already
  loaded appear at once, as before.
- Preferences in a clearer order, in 8 pages: General (startup, look and language, updates,
  permissions, performance, about), Clipboard Bar, Capture, History, Copy & Paste, Shortcuts,
  Devices, Data & Backup. Preferences opens on General. Every setting is still there with its
  value; the search still finds a setting by the name of its former page, such as "Interface" or
  "Actions".

### Fixed

- On Windows an ignored app from the Microsoft Store stays ignored when it updates. Its folder has
  the version in the name, so after each update Plico took it for a new app and recorded its copies
  again. The same goes for the automatic pinboard rules made for that app. Choices already saved
  work again without doing anything.
- The same on Windows for apps that install each version in a folder of its own, such as Discord and
  Figma (`app-1.2.3`): ignored apps stay ignored and pinboard rules keep working after an update, and
  Preferences lists the app once.
- On Windows, adding one of these apps by hand in Preferences (Ignored Apps or an automatic pinboard
  rule) works when you pick the file outside the version folders, such as `Discord\Discord.exe`. That
  file only starts the app in its newest `app-1.2.3` folder, so the choice was saved and never
  applied; now Plico saves the app it starts. `Update.exe` is refused with a message that says which
  file to pick. A choice already saved on one of those files is left as it is and still does not
  apply: remove it and add the app again.
- On Windows an ignored app is always in the "Ignored Apps" list, also when it is not running. It
  could be missing after a restart, and the next change to the list removed it.
- On Windows cards and filters show an app by its real name, "Microsoft Teams" and not "ms-teams",
  and Store apps such as Calculator by their own name and icon instead of those of the Windows
  process that hosts them. Cards already in the history follow at the next copy from that app.
- On Windows small app icons with wide empty margins fill their space, and an app is listed once in
  the filters and in Preferences, not once per installed version.
- With many pinboards, the tabs that do not fit go to the "more" menu instead of being cut off at
  the edge of the bar.
- In a short Preferences window with an update available, the side bar scrolls instead of hiding the
  space used by Plico below the bottom edge.
- On Windows the first press of Space after the bar opened showed no preview; it had to be pressed
  again.
- On Windows the submenus of a card's menu line up with the row they open from, and their rows are
  no longer indented when none of them has a check mark.
- With an arrow key held, the cards scroll along with the selected one. They stood still until the
  key was released, with the selected card off the screen.
- The choice lists in Preferences are as wide as their longest option. With "Dark" chosen, the
  Theme list cut "Follow system" short.

### Removed

- The vertical list window inherited from EcoPaste. Plico always opens as the bar at the bottom of
  the screen: the "Follow Cursor", "Center of Screen" and "Remember Position" choices are gone from
  Preferences, and anyone who used them gets the bar after the update, with history, pinboards and
  every other setting kept.
- The preferences that only changed that list: visible quick actions, maximum text lines, maximum
  image height and show original on hover. The "Quick Actions" section, left with the deletion
  options only, is now called "Deletion".

## [1.4.1] - 2026-12-16

### Fixed

- The first-launch setup window can now be moved: drag it by its top bar or by the step title.
- Setup steps taller than the window now scroll. In "Set Shortcuts" the last shortcut was cut off
  under the Previous and Next buttons.

## [1.4.0] - 2026-12-16

### Added

- Preferences now has a Devices tab for enabling local network sharing and managing saved
  pairings. Use Add device on both computers and compare the six-digit code to pair them. On
  Windows, turning sharing on first explains the Windows Firewall rule it needs, then asks for
  administrator approval once; "Reset LAN trust" can remove the rule again, and so does
  uninstalling Plico. Paired devices with the same name are numbered: "Mac", "Mac (2)".
- Send to, in the menu of a text card, sends its plain text to a paired Mac or PC on the same
  network. Plico says when the text arrived, or why it did not: in the clipboard window while it
  is open, otherwise with a system notification. Text over 256 KB is never sent.
- "Allow sensitive content", in Preferences › Devices, lets Send to carry keys, tokens and sign-in
  links between your own devices. It is off by default and must be on at both ends; the other
  device saves them as sensitive, so they are redacted there too. Cards from excluded apps are still
  never sent, nor are copies marked by password managers, unless they hold such a key or link.
- A card received from another device shows a device icon and its name, in the clipboard window
  and in the preview. When one arrives while the clipboard window is open, the highlighted card
  stays the same, so Enter never pastes a text that just came from the network.

### Security

- Sensitive cards copied or pasted from Plico now carry the same privacy markers password managers
  use: Windows clipboard history (Win+V), its cloud sync and other clipboard managers are told not
  to keep them. Pasting works as before, also for "Paste as" and several cards at once.
- Deleted cards no longer stay readable inside the database files, the search index or backups
  made from now on. What older versions left behind is erased once, in the background, at the
  first launch.
- Redacted sensitive text shows less: lines under 12 characters are fully hidden and longer ones
  show at most a quarter of their characters. A 9-character password used to show 8.
- A copy whose Windows "keep out of clipboard history" flag cannot be read now counts as private.
- Stripe, GitLab, npm and Google API keys are now recognized as sensitive, like the keys of the
  other providers: redacted, and never sent to another device unless you allow it.
- Updated `react-router` for its published advisories; the affected server features are not used.
- On Windows, "Run as administrator" starts Plico without a User Account Control prompt only
  when Plico is installed in a folder that only administrators can change. With a per-user
  install, any program of the user could replace Plico and get administrator rights through
  that launch: Plico now deletes it at its next elevated start and asks through UAC instead.
- Tasks of "Run as administrator" that a Plico without administrator rights cannot delete (the
  option turned off, a per-user install, a task that starts another copy, or EcoPaste's own
  task) no longer stay until an elevated start: Plico shows
  a notification at launch and a "Remove tasks" button in Preferences › Permissions, turning the
  option off removes them too, and installing for the current user removes them, each after one
  User Account Control prompt.
- On Windows, the tasks of "Run as administrator" are registered with the Task Scheduler
  directly, no longer through a temporary file that another program of the user could swap
  before it was read, and Plico checks that each stored task starts only Plico.
- On Windows, Plico started as administrator no longer keeps environment values any program of
  the user can set: `PATH`, `SystemRoot` and the other system variables take their machine
  values, only the user's folder and identity variables stay (WebView2 overrides such as
  `WEBVIEW2_*` are dropped), and DLLs load only from the app and system folders.
- The cleanups of unused images, file thumbnails, link previews and the resource cache never
  follow a link or junction in the data folder, and delete a file only after checking it is
  still inside that folder, so they cannot be pointed at files outside it.

## [1.3.3] - 2026-12-11

### Fixed

- Favorite and pinned items protected in Preferences are now refused by the app core, not only
  hidden in the shelf, so no delete path can remove them.
- On Windows, the shelf keyboard, outside-click and Win+V hooks stop and restart cleanly when
  toggled quickly, and a crashed background task no longer breaks later actions.

### Security

- Encrypted backup imports reject Argon2 settings that exceed the supported resource limits.
- Backup import limits file size to 16 GiB and checks ZIP entry counts, extraction sizes and
  available disk space. Export checks the same archive limits. Plain imports stream from disk,
  and the backend clears the backup password and key derivation state from memory after use.
- Updated dependencies with published advisories: certificate checks for update downloads
  (`rustls-webpki`), JSON parsing (`serde_json`) and cookie handling (`cookie`).
- Backup import uses the current ZIP library (`zip` 9) and a newer bundled SQLite (3.54+);
  SQLite journal files inside an imported backup are discarded before its database is opened.

## [1.3.2] - 2026-12-07

### Added

- Open image cards in the system editor from the card menu or the edit shortcut.
  Saving the working copy adds the edited image to History and keeps the original.

## [1.3.1] - 2026-12-06

### Added

- **Automatic pinboards** can file new copies by source app and content type. Configure rules
  under History in Preferences.

### Fixed

- On Windows, excluded executable paths match regardless of ASCII letter case or a verbatim
  path prefix.
- Plico no longer records its own plain-text writebacks as new copies when the text has
  surrounding whitespace.

## [1.3.0] - 2026-12-05

### Added

- **Show in History** jumps from a search result, a filtered list, Favorites or a pinboard to
  the card and its neighbors in copy order.

## [1.2.10] - 2026-12-05

### Fixed

- macOS: Plico no longer quits by itself about a minute after you close the preview (Space) or
  the Paste Stack. With lightweight mode on, freeing the hidden window released it twice and
  crashed the app.

## [1.2.9] - 2026-12-05

### Fixed

- An image copied with right-click → Copy image in Chrome, Edge and apps built on them (Codex,
  Slack, …) is no longer lost: these apps empty the clipboard first and put a big image on it only
  once it is ready, and Plico now waits for it instead of seeing an empty copy.
- Cells copied from Excel (and text from Word or PowerPoint) are kept as text, with their table
  or formatting, instead of as a picture of the selection.
- A copy whose formatted version is over the text size limit (a web page selection with images
  inside, …) is kept as plain text instead of being dropped.
- Pasting copied files that were moved or deleted since says so in your language; when only some
  are gone, the others are pasted.
- Pasting an image no longer adds a second copy of it to the history. On macOS the image is
  pasted exactly as it was copied, without being encoded again.
- History cleanup ("keep for" and "at most N items") counts from the last time you copied or
  pasted an item, as the list order does: an old item you copied again today is no longer the
  first one removed.
- Importing a backup applies its shortcuts, tray icon, language, launch at login and Dock /
  taskbar icon right away, not only after a restart.
- Undo delete after a backup import that replaces the history no longer brings back an item from
  the old history.
- Copies made while the shelf was closed show up when it opens, also with "scroll to the start
  on open" turned off.
- Clearing the history or importing a backup while the list is scrolled no longer leaves the
  removed cards on screen; undo delete in a scrolled list brings the card back and keeps the
  keys working.
- Hiding the open pinboard goes back to all items instead of still filtering by it.
- The preview shows the new text of an item you just edited.
- The cards no longer blink when a link preview arrives or an item is pinned.

## [1.2.8] - 2026-12-04

### Added

- A privacy policy ([PRIVACY.md](./PRIVACY.md)): what Plico keeps on your computer, the two
  times it goes online (update check, link previews) and how to turn them off. The Windows
  installer shows a short version of it above the license.

### Fixed

- Code in the Paste Stack panel reads "Code · <language>" in the code color, as on its card,
  instead of "Text".
- Windows: the language of code copied from VS Code (and editors built on it) is recognized also
  when the clipboard hands over a slightly larger buffer than the editor wrote.
- Privacy: when something inside Plico fails unexpectedly, the log keeps only messages written in
  the code, never a message that could quote what you copied.
- Windows: uninstalling Plico now also removes its launch-at-login entry, the scheduled tasks of
  "Run as administrator" and the `plico://` link of the update notification, so nothing is left
  trying to start a removed Plico.
- The "Plico … is available" notification now acts on the update: its **Update and restart**
  button downloads and installs it, and a click on the notification opens Preferences with the
  update card. On Windows this also works from the notification center, where a click used to do
  nothing; Plico registers a `plico://` link for the current user to make that possible. With
  "Run as administrator" on, the notification stays as before (no button).

## [1.2.7] - 2026-12-04

### Added

- Check for updates on demand: a **Check now** button under "Check for updates" in Preferences →
  Interface → System and a **Check for Updates…** item in the tray menu, both available while
  update checks are on. Plico asks GitHub at once instead of waiting for the daily check;
  Preferences answers with a message, the tray menu with a system notification (also when Plico
  is up to date or GitHub cannot be reached).

### Fixed

- Windows: with "Run as administrator" and launch at login both on, Plico no longer asks for
  administrator permission (User Account Control) at every login; only the first launch after
  this update asks once. The administrator launch now also starts on battery power, and Windows
  no longer stops Plico after it has been running for 3 days.

## [1.2.6] - 2026-12-04

### Added

- Code in the shelf: a card of copied code reads "Code · <language>" and shows the code in color,
  in the card and in the preview, in the light and dark theme. The language comes from VS Code
  (and editors built on it) when it says so, otherwise from a guess; C, C++, Swift, Kotlin, PHP,
  Ruby, TOML, Dockerfile and diffs are now recognized too. Items copied before keep no language
  until they are copied again.
- "Paste As" gets four more forms: colored code (for Word, Outlook, Notes and other apps that
  paste formatted text; not PowerShell), formatted SQL, indented XML, and code without the
  prompts (`$`, `>>>`, `PS C:\>`) and line numbers of a terminal or a listing. Each is offered only
  when it changes something.

### Fixed

- Windows: HTML copied from apps that leave out its page context (`StartHTML:-1`) no longer
  shows the clipboard header as text, and pasting it no longer adds a duplicate card. Cards
  saved before the fix paste and drag out without the header, but still show it in the card.
- Windows: pasting an HTML card whose source is only a fragment no longer adds a duplicate card.

## [1.2.5] - 2026-12-04

### Added

- "Paste As" for text items, in the item menu or with ⌥/Alt+Enter on the selected card:
  Markdown (from formatted text copied from a web page, Word or Outlook), Markdown link (for a
  link, titled with its preview), code block (named after the language Plico recognizes, plain
  fence when unsure) and inline code (one-line text). The menu shows only the forms that change
  something; the last one used is checked (macOS) or highlighted (Windows). The conversion runs
  on the device at paste time, the history keeps the original item and counts the paste as a
  use; content too large or too deeply nested is refused with a message and nothing is pasted.
- "Paste As" also offers formatted text (Markdown pasted into Notes, Word or Outlook arrives with
  headings, bold, lists and tables), indented JSON and compact JSON (keys and numbers kept as
  written), and works on a multi-selection: the selected cards are joined, then converted.

## [1.2.4] - 2026-12-04

### Added

- Rename: Enter saves the title, Shift+Enter starts a new line, Esc cancels; a hint under the
  field says so.
- Pinboard dialog (new / edit): Enter in the name field saves.

### Changed

- The pinboard dialog opened from the shelf is compact and fits inside the shelf: name, color and
  icon on one row each, the custom SVG icon as a tile next to the presets.
- Windows: the item context menu works from the keyboard while it is open. ↑ / ↓ (or Tab) move,
  Enter or Space pick, → opens "Move to pinboard" and ← closes it, Esc closes the menu.
- Shelf: ⌘/Ctrl+A selects every card of the view (up to 500); Home / End go to the first / last
  card, PgUp / PgDn move by a page; Shift+F10 or the Menu key opens the selected card's menu next
  to the card. Windows: plain Delete removes the selected card.
- Preferences: ⌘/Ctrl+F goes to the settings search, Enter opens the first result, Esc clears it.
- Backup: Enter in the password field exports or imports (in export it first moves on to the
  confirmation).
- Welcome guide: Enter goes to the next step, Esc closes it.

### Fixed

- A dialog over the shelf (pinboard, rename, delete or clear confirmation) now keeps the keyboard:
  on macOS typing a space in a pinboard name opened the preview and the arrows did not move the
  caret, and Enter could paste the selected card behind the dialog.
- Windows: after clicking a color or an icon in the pinboard dialog, Enter and Esc reached the
  shelf instead of the dialog.
- Windows: arrows, Enter and Esc pressed with the context menu open moved the selected card,
  pasted it or closed a filter, instead of acting on the menu.

## [1.2.3] - 2026-12-03

### Added

- The tray icon shows an orange dot while a new version is ready to install; its tooltip names the
  version.

## [1.2.2] - 2026-12-03

### Added

- In-app updates on Windows and macOS: when a new version is out, Plico shows a system
  notification (once per version); **Update and restart** in the tray menu or in Preferences
  downloads it, checks its signature, installs it and restarts Plico. Nothing installs without
  your click. Plico 1.2.0 and 1.2.1 still need this version installed by hand once.

## [1.2.1] - 2026-12-02

### Added

- macOS builds in the release: a universal `.dmg` (Apple Silicon and Intel), not notarized,
  signed with a stable certificate so the Accessibility permission survives updates.

### Changed

- Dependencies: Tauri 2.12.7 with matching plugins, React 19.3, Ant Design 6.7.

## [1.2.0] - 2026-12-01

### Added

- Update notice: once a day Plico checks GitHub Releases and, when a newer version exists, shows
  a tray item and a Preferences card that open the release page. Turn it off in Preferences →
  Interface → System ("Check for updates"). Nothing you copy is sent.
- Security policy with private vulnerability reporting, issue and pull request templates.

### Changed

- History cleanup and "Clear history" never delete items saved in a pinboard.
- The Windows installer offers Italian first.

### Removed

- The inherited auto-updater (it pointed at EcoPaste's endpoint and signing key).

## [1.1.0]

First version as Plico, forked from EcoPaste 1.1 and reworked to feel like Paste for macOS on
Windows 11 and macOS:

- Bottom shelf on the cursor's monitor that never steals focus, with horizontal cards, large
  previews (text, images, colors, links, files), translucent panel and light / dark theme.
- Keyboard first: type to search without focusing, arrows, Enter to paste, Shift+Enter for plain
  text, Space for a full preview, Ctrl/⌘+1…9 quick paste, multi-select, Paste Stack.
- Pinboards (named, colored, an item can be in several), custom titles, text editing, undo
  delete, pin to the top, drag out to other apps, drag onto a pinboard.
- Search: full-text, by type, by app, by date, plus text recognized in images (OCR).
- Privacy: everything stays local; password-manager markers respected, apps can be excluded,
  secrets are hidden, link previews skip sensitive and local links.
- Retention, backup / restore (`.plicobak`, `.ecopastebak` import), EcoPaste data migration.
- Italian (default), English and Simplified Chinese.
