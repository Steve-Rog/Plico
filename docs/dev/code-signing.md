# Windows code signing (SignPath)

The `authenticode` job of `.github/workflows/release.yml` can have
[SignPath](https://about.signpath.io/) Authenticode-sign the Windows installer. It is **not
configured**: the SignPath Foundation (free open-source program) application was declined for
lack of public visibility, so the job passes the unsigned installer through and releases keep
working. Reapply once the project is better known, or use a paid SignPath plan; with a paid plan
the certificate is not SignPath Foundation's, so adapt the subject check in the job and the
release body text.

## Order of the release jobs

1. `windows` builds the NSIS installer and uploads it as the `windows-unsigned` artifact.
2. `authenticode` (environment `release`, no checkout, no dependency code) submits that artifact
   to SignPath, waits for the manual approval, checks the signature and uploads the signed
   installer as `plico-windows`.
3. `sign` computes the updater's minisign signature over the **signed** installer, so the
   `.sig` in `updater.json` matches the file users download. Never Authenticode-sign after it.
4. `publish` attaches `plico-*` artifacts only; the unsigned installer never reaches a release.

Only the installer is signed; `Plico.exe` inside it is not (NSIS installers cannot be signed in
depth, and signing the app before bundling would need the SignPath token in the build job).

## Setup once SignPath is available

Before (re)applying to the Foundation program, add the "Code signing policy" README section it
asks for (attribution, roles, privacy link); it states that releases are signed, so it stays out
of the README while they are not.

In SignPath:

1. Add the predefined **GitHub.com** trusted build system and link it to the project; install
   the SignPath GitHub App on `Steve-Rog/Plico`.
2. Artifact configuration (default for the project). `upload-artifact` zips the installer, so
   the root is `<zip-file>`:

   ```xml
   <?xml version="1.0" encoding="utf-8"?>
   <artifact-configuration xmlns="http://signpath.io/artifact-configuration/v1">
     <zip-file>
       <pe-file path="Plico_*-setup.exe" product-name="Plico">
         <authenticode-sign />
       </pe-file>
     </zip-file>
   </artifact-configuration>
   ```

   The version needs no restriction here: the `meta` job already fails a tag that does not
   match `package.json`, which is the installer's version.
3. Signing policy `release-signing` with manual approval by the maintainer,
   build policy `runners: require_github_hosted: true`.
4. A submitter API token for a CI user with only the "submitter" role on that policy.

In GitHub (Settings → Environments → `release`, main only):

| Kind | Name | Value |
|---|---|---|
| Secret | `SIGNPATH_API_TOKEN` | the submitter token |
| Variable | `SIGNPATH_ORGANIZATION_ID` | the organization id |
| Variable | `SIGNPATH_PROJECT_SLUG` | the project slug, e.g. `Plico` |
| Variable | `SIGNPATH_SIGNING_POLICY_SLUG` | `release-signing` |

With `SIGNPATH_ORGANIZATION_ID` set, every release run stops at `authenticode` until the
signing request is approved in SignPath (the job waits up to an hour).

## After the first signed release

- README "Download" and the release body: drop "not code-signed yet" (the release body already
  switches by itself when the installer is signed).
- `docs/ROADMAP.md`: M7 code signing done for Windows.
