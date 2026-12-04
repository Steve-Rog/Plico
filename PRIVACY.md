# Privacy

Plico is a clipboard manager, so it stores what you copy: text, images, files and the app you
copied from. All of it stays on your computer. Plico has no account, no telemetry, no analytics
and no crash reporting.

## What stays on your computer

- The clipboard history, images and their thumbnails, pinboards, notes and settings.
- Text recognized in images (OCR), which runs on the device (macOS Vision, Windows OCR).
- Backups (`.plicobak`), written only where you choose and encrypted by default.
- Logs, which record what Plico did (ids, kinds, sizes), never what you copied.

By default, copies that a password manager marks as concealed are not recorded, and keys and
tokens Plico detects are hidden on screen (they are still stored, like the rest of the history,
unless you turn that off in Preferences).

## When Plico connects to the internet

Plico makes network requests in two cases only. Both can be turned off.

### Update check

Once a day, and whenever you choose **Check now** in Preferences or **Check for Updates…** in
the tray menu, Plico downloads a small file (`updater.json`) from this repository's GitHub
releases to see whether a newer version is out. The request carries a User-Agent with Plico's
version and nothing else from Plico; like any connection, it shows your IP address to GitHub,
whose [privacy statement](https://docs.github.com/site-policy/privacy-policies/github-general-privacy-statement)
applies. An update is downloaded only when you choose **Update and restart**, and installed only
if its signature matches the key built into Plico.

Turn it off: Preferences → Interface → **Check for updates**.

### Link previews

For links in your history (when you copy one, and for older link cards shown without a
preview), Plico loads the title, image and icon of that page to show them on the card. The page
comes from the site the link points to (and where it redirects); the image and icon come from
the addresses the page names, which can be other sites. The requests carry a User-Agent with
Plico's version, no cookies and no other clipboard content. A preview that failed is tried again
after a day. Plico never does this for items marked sensitive, for local or private network
addresses, or for links that look like they carry a token, a code or a signature. Those sites'
own privacy policies apply to these requests.

Turn it off: Preferences → Actions → **Link previews**.

## Third-party components

The interface is drawn by the system web view (Microsoft Edge WebView2 on Windows, WebKit on
macOS) from Plico's own local files. These components are part of the operating system and
follow its privacy settings.

## Removing your data

Delete items or the whole history from the shelf and Preferences. On Windows the uninstaller
offers to delete Plico's settings and data as well, from the default data folder; a data folder
you moved elsewhere in Preferences is left for you to delete.

## Contact

Questions or concerns: open an issue at <https://github.com/Steve-Rog/Plico/issues>.
