# Privacy

Plico is a clipboard manager, so it stores what you copy: text, images, files and the app you
copied from. All of it stays on your computer, unless you send a card to another device of yours
([Sharing on the local network](#sharing-on-the-local-network), off by default). Plico has no
account, no telemetry, no analytics and no crash reporting.

## What stays on your computer

- The clipboard history, images and their thumbnails, pinboards, notes and settings.
- Text recognized in images (OCR), which runs on the device (macOS Vision, Windows OCR).
- Backups (`.plicobak`), written only where you choose and encrypted by default.
- Logs, which record what Plico did (ids, kinds, sizes), never what you copied.

By default, copies that a password manager marks as concealed are not recorded, and keys and
tokens Plico detects are hidden on screen (they are still stored, like the rest of the history,
unless you turn that off in Preferences).

The history, images and settings are ordinary files, in your user folder or the data folder you
chose; Plico does not encrypt them. Disk encryption (BitLocker, FileVault) protects them while the computer is off, but another
program running under your user account can read them.

## When Plico connects to the internet

Plico connects to the internet in two cases only. Both can be turned off.

### Update check

Once a day, and whenever you choose **Check now** in Preferences or **Check for Updates…** in
the tray menu, Plico downloads a small file (`updater.json`) from this repository's GitHub
releases to see whether a newer version is out. The request carries a User-Agent with Plico's
version and nothing else from Plico; like any connection, it shows your IP address to GitHub,
whose [privacy statement](https://docs.github.com/site-policy/privacy-policies/github-general-privacy-statement)
applies. An update is downloaded only when you choose **Update and restart**, and installed only
if its signature matches the key built into Plico.

Turn it off: Preferences → General → **Check for updates**.

### Link previews

For links in your history (when you copy one, and for older link cards shown without a
preview), Plico loads the title, image and icon of that page to show them on the card. The page
comes from the site the link points to (and where it redirects); the image and icon come from
the addresses the page names, which can be other sites. The requests carry a User-Agent with
Plico's version, no cookies and no other clipboard content. A preview that failed is tried again
after a day. Plico never does this for items marked sensitive, for local or private network
addresses, or for links that look like they carry a token, a code or a signature. Those sites'
own privacy policies apply to these requests.

Turn it off: Preferences → Capture → **Link previews**.

## Sharing on the local network

**Share over the local network** (Preferences → Devices) lets you send a text card to another PC or
Mac of yours. It is off by default. While it is off, Plico does not announce itself, listen or look
for other devices. There is no server and no account, and nothing goes through the internet: the
text goes directly from one device to the other on the same network.

**Who can receive.** Only devices you paired by comparing a six-digit code on both screens. Every
transfer is encrypted (TLS 1.3), and each device checks the key saved when you paired them. You can
stop receiving from one device, remove it, or turn sharing off at any time.

**What is sent.** The plain text of the card you choose with **Send to**, up to 256 KB.
If you turn on **Send automatically** for a paired device, each new text copy can also go to that
device. Copies marked by a password manager are excluded from automatic sharing. If you copy
again a text that a device sent you, it can go to your other devices, never back to that one.
Images, files, formatting, notes, pinboards and the name of the app you
copied from stay on your computer. Cards from excluded apps are never sent. Copies marked by a
password manager, which Plico records only if you turn off **Ignore Password Managers**, are not
sent either, with one exception: a key, token or sign-in link that Plico recognizes, when you allow
sensitive content.

**Sensitive content.** Keys, tokens and sign-in links are refused, unless you turn on **Allow
sensitive content** on both devices; the one that receives must also have **Save Sensitive Content**
on (Preferences → Privacy). It then keeps them in its history, marked as sensitive, and in the
backups made there. Plico recognizes common formats only: an ordinary password that nothing marks as
private looks like any other text, and can be sent.

**On the other device.** The text becomes a card in its history, with the name of the device it came
from. Deleting it on one device does not delete it on the other. A paired device can send at most 30
texts a minute, and each one takes space in the history that receives it.

**What others on the same network can see.** This also applies to public networks, such as a hotel
or a café, where you may prefer to turn sharing off.

- That this computer runs Plico, on which address and port. On Windows the computer name is visible
  too; on both systems the device name is visible while the Add device window is open. These names
  often contain your own, and a paired device shows yours on the cards you send it.
- This device's public key, to anyone who connects to it. It does not change, so it can be used to
  recognize the same device on another network. It does not allow reading or sending cards.
- When two devices exchange data and roughly how much, never the text.

Someone on the same network can also announce devices that do not exist. They may fill the list of
nearby devices; they cannot become paired without you confirming the code.

**What is stored.** The paired devices (name, public key, pairing date) and the sharing choices are
kept on this computer, outside the settings and the `.plicobak` backups. The private key is protected
by Windows for your user account, or kept in the macOS Keychain. On Windows, sharing also needs a
rule in Windows Firewall, which Plico adds only after you approve it: incoming connections for Plico,
from the same network. **Reset LAN trust** can remove it.

Turn it off: Preferences → Devices → **Share over the local network**.

## Third-party components

The interface is drawn by the system web view (Microsoft Edge WebView2 on Windows, WebKit on
macOS) from Plico's own local files. These components are part of the operating system and
follow its privacy settings.

## Removing your data

Delete items or the whole history from the shelf and Preferences. On Windows the uninstaller
offers to delete Plico's settings and data as well, from the default data folder; a data folder
you moved elsewhere in Preferences is left for you to delete. The same option deletes the paired
devices and this device's key. The uninstaller also removes the firewall rule of local network
sharing; if you decline the administrator prompt, or uninstall silently, the rule stays and you can
delete "Plico LAN sharing" in Windows Firewall. On macOS this device's key stays in the Keychain
(search for `app.plico.lan` in Keychain Access).

Cards you sent to another device stay in that device's history until you delete them there.

## Contact

Questions or concerns: open an issue at <https://github.com/Steve-Rog/Plico/issues>.
