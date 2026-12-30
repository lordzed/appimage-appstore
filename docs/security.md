# Security & privacy

AppImage Appstore downloads and executes software, so the trust boundaries are
kept explicit and small.

## Catalog integrity

- The seeded catalog (`database/apps.json`) is curated and embedded in the
  binary. It is written to the data directory only if missing.
- New apps enter the catalog **only** through a submission that a human
  explicitly approves in the Review queue (or `appstore approve`). Pending and
  rejected submissions are never shown on Discover, Spotlight, search or the
  public app page; they exist only in `submissions.json` and the Review tab.
- Approving a submission copies its validated metadata into `apps.json` and
  marks the submission `approved`. Rejecting keeps it out of `apps.json` and
  records the reviewer's note.

## Submission validation

- Only two source shapes are accepted, and only over HTTPS:
  - `https://github.com/<owner>/<repo>`
  - `https://gitlab.com/<group>/<project>` (GitLab nested groups are joined
    into a single project path; note that the canonical host is `gitlab.com`).
- Credentials in the URL, query strings, fragments, ports, non-HTTPS schemes,
  `http://`, look-alike hosts (`github.com.evil.example`), raw IPs and other
  hosts are rejected. Owner/group/project names must match the provider's
  allowed character set and cannot be `.`/`..`.
- Repositories already in the catalog, already pending, or previously rejected
  (same canonical `owner/repo`) cannot be re-submitted.
- Metadata is fetched **once** at submission time from the provider's API
  (`https://api.github.com` / `https://gitlab.com/api/v4`) and the repository's
  raw README. Nothing is fetched again until a human reviews; images are
  fetched lazily by the UI and only over HTTPS.
- Category and descriptive fields either come from validated heuristics or are
  normalised against the fixed category list. Reviewer notes, names and
  comments are length-limited and trimmed.

## Download and install safety

- Download URLs come from the release metadata and must be `https://` URLs.
  Optional downloads are capped (default 1 GiB, configurable in `config.json`
  and validated to be non-zero) and streamed to a `.part` file.
- Before an AppImage replaces anything, the downloaded bytes must start with
  the ELF magic (`\x7fELF`). HTML error pages, empty files and other formats
  are rejected.
- Files are written atomically: download to `<name>.part`, validate, then
  rename into place. A failed update leaves the previously installed AppImage
  untouched.
- Installed file names are derived and sanitised from the app id and release
  version (`<id>-<version>.AppImage`, one leading `v` stripped, unsafe
  characters replaced) and must end in `.AppImage`.
- Installs try the user's apps directory (`~/.local/bin` or config) so no root
  privileges are needed.
- Updates apply in place by replacing the managed AppImage path after the new
  file has been validated; the installed record tracks version, size and
  timestamp.

## Uninstall safety

- The path to remove must resolve (canonicalised, with symlinks followed) to a
  direct child of the canonical apps directory and end in `.AppImage`. Anything
  else is refused with an error. Only the managed file is removed; other
  files, and anything outside the apps directory, are never touched.

## Local data and privacy

- Everything the app stores — catalog, submissions, comments, installed
  records, config, logs — lives in the per-user directories listed in
  [architecture.md](architecture.md#runtime-paths). No telemetry, accounts or
  third-party analytics.
- The only outbound HTTP requests are: provider API + raw README at submission
  time, release lookup during update checks, asset downloads during install or
  update, and HTTPS image fetches for app icons/screenshots in the UI.
- Comments are local-only and displayed with egui labels, so they are rendered
  as inert text.
- Repository descriptions and release notes are cleaned of HTML before being
  stored; the Markdown renderer only creates clickable actions for `http(s)`
  URLs, opens links via the OS default handler (`open` crate), and never
  executes repository content.
- No `unsafe` code is allowed anywhere in the workspace (`unsafe_code = "forbid"`).

## Launching installed apps

- `open` runs the managed AppImage path from `installed.json` after verifying
  the file still lies inside the apps directory, using the platform launcher
  without invoking a shell.
- AppImages are third-party binaries. Human review is the trust gate; the
  catalog only lists repositories whose latest release ships an x86_64
  AppImage.

## Known limitations

- The catalog is a local JSON file, so anyone with write access to the user's
  data directory can edit it. Review workflow protects against the network,
  not against a compromised local account.
- There is no code signing or hash pinning of upstream assets beyond transport
  security (HTTPS), size limits and ELF validation.
- Submitting apps requires network access to GitHub/GitLab; unauthenticated API
  rate limits apply.
