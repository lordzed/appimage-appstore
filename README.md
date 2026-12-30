# AppImage Appstore

A native desktop catalog and downloader for Linux AppImages, written in Rust with
[`egui`](https://github.com/emilk/egui). Browse a curated list of human-approved apps,
open a dedicated page for each one, install / uninstall / launch AppImages, submit
GitHub or GitLab repositories for review, check installed apps for updates once a day,
and leave local comments — all stored as plain JSON in your home directory.

The app itself ships as a single x86_64 AppImage for Ubuntu 22.04+ (X11 and Wayland).

![status](https://img.shields.io/badge/license-MIT-blue.svg)

## Features

| ID | Feature | Where |
|----|---------|-------|
| F1 | Submission fetches repo metadata once from GitHub/GitLab, then stores it locally | **Submit app** dialog, `appstore submit` |
| F2 | Installed apps are checked for updates once per day; an in-app notification appears when updates are found | startup check, **Updates** tab, `appstore check-updates` |
| F3 | Dedicated app page: screenshots, description, stars/forks, category, license, release notes, source link | click any app card |
| F4 | Install, uninstall and open from the app page (with confirmation dialogs) | app page, **Updates** tab, CLI |
| F5 | Local comment section on each app page | app page, `appstore comments` / `add-comment` |

Other parts of the interface:

- **Discover** — catalog grid/list with search, category filter, sorting, installed-only filter.
- **Spotlight** — newest approved apps, with a hero card for the latest addition.
- **Updates** — update status, per-app update buttons, check-now, and error reporting.
- **Review queue** — pending submissions with a metadata preview, Approve / Reject with a reason, and history.
- **Theme switch** — cycle System → Dark → Light from the top bar; the UI has purpose-built palettes, no GTK/KDE dependency.

### Security model (short version)

- A submission **never** appears in the catalog until a human approves it in the Review tab.
- Only `https://github.com/<owner>/<repo>` and `https://gitlab.com/<group>/<project>` URLs are accepted; paths, credentials, query strings, and non-Linux hosts are rejected.
- Downloads and images must be HTTPS, are size-capped (1 GiB downloads by default), and downloaded files are validated for the ELF magic bytes before they replace an existing AppImage.
- Uninstall only removes files inside the managed apps directory whose names end in `.AppImage`.
- Submissions are deduplicated against the catalog and the pending queue.
- Comments are local-only and rendered as plain text.

Details are in [docs/security.md](docs/security.md).

## Quick start

```bash
# Requirements: Rust 1.80+ (stable works), and on Linux the usual windowing
# headers for egui/eframe: libxkbcommon-dev, libwayland-dev, libx11-dev,
# libgl1-mesa-dev (Ubuntu/Debian package names).

cargo run --release -p appstore          # open the desktop store
cargo test --workspace                   # run all tests
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
```

Running the binary without a subcommand opens the GUI:

```bash
cargo run -p appstore -- --tab spotlight
```

## Using the store

- **Search**: click the search box in the sidebar (or press `Ctrl+F`); typing jumps back to Discover.
- **Keyboard**: `F5` / `Ctrl+R` refresh the catalog (and check for updates if apps are installed),
  `Ctrl+F` focus search, `Ctrl+1..4` switch tabs, `Esc` go back from an app page.
- **Ordering**: choose Sort (Stars, Recently updated, Recently added, Name) and Grid/List layout on Discover.
- **Install**: open an app page and click *Install*. A confirmation dialog shows the release, asset and size before anything is downloaded. After installation the app can be launched from the app page, the catalog, or the Updates tab.
- **Updates**: on first launch each UTC day the store checks installed apps once. If newer releases exist a notification toast appears and the Updates tab badge shows the count. Updates are downloaded, validated and swapped in place.
- **Submit**: *Submit app* in the top bar. Choose a category (or leave *Auto-detect*), optionally add notes for the reviewer, and submit. Metadata (name, summary, description, screenshots, stars, AppImage asset) is fetched once at submission time; re-submitting the same repo is rejected.
- **Review**: submissions appear under **Review queue**. Approving publishes the app to Discover and Spotlight; rejecting asks for an optional reason.
- **Comments**: on any app page, write a comment (optional display name) and post with the button or `Ctrl+Enter`.

## Command line

The same binary doubles as a scripting / administration tool over the same JSON database:

```text
appstore [--root DIR] [--json] [--tab discover|spotlight|updates|review]

  list [--search TEXT] [--category NAME] [--installed]
  show <app>
  submit <url> [--category NAME] [--notes TEXT]
  approve <submission-id>
  reject <submission-id> [--note TEXT]
  install <app>
  uninstall <app>
  open <app>
  comments <app>
  add-comment <app> --body TEXT [--author NAME]
  check-updates
  update <app>
  status
```

- `--root DIR` uses a repository-style layout (`DIR/database`, `DIR/app-config`, `DIR/logs`, `DIR/apps`) instead of the per-user XDG directories. Great for testing and CI.
- `--json` prints machine-readable JSON for every subcommand except the GUI.

```bash
cargo run -p appstore -- --root ./demo status
cargo run -p appstore -- --root ./demo list --category Office
cargo run -p appstore -- --root ./demo add-comment joplin --author Ada --body "Great offline notes"
```

## Where data lives

| What | Default Linux location | Override |
|------|------------------------|----------|
| Catalog, submissions, comments, installed records | `~/.local/share/appimage-appstore/database/` | `APPSTORE_DATA_DIR` |
| Config (`config.json`) | `~/.config/appimage-appstore/` | `APPSTORE_CONFIG_DIR` |
| Installed AppImages | `~/.local/bin/` | `APPSTORE_APPS_DIR` or `apps_dir` in config |
| Logs | `~/.local/state/appimage-appstore/logs/` | `APPSTORE_LOG_DIR` |

The approved catalog (`database/apps.json`) and default config are embedded in the
binary and written on first run if missing. `submissions.json`, `comments.json` and
`installed.json` are created on demand.

## Building the AppImage

The release artifact is built on Linux x86_64:

```bash
packaging/build-appimage.sh
# -> dist/appimage-appstore-0.1.0-x86_64.AppImage
```

The script compiles the release binary, assembles an AppDir with `AppRun`, the
`.desktop` file, AppStream metainfo and hicolor icons, then bundles it with
`linuxdeploy` + `appimagetool` (downloaded into `dist/tools/` on first use; tools run
with `APPIMAGE_EXTRACT_AND_RUN=1`, so FUSE is not required).

GitHub Actions (`.github/workflows/ci.yml`) runs formatting, clippy and tests on
Ubuntu 22.04, then packages the AppImage and uploads it as an artifact; pushing a
`v*` tag also attaches it to a GitHub release.

See [docs/release.md](docs/release.md) for the release checklist and rollback plan.

## Project layout

```text
crates/
  app-core/   domain model, JSON storage, HTTP, metadata fetch, install/update, review, platform helpers
  app-ui/     egui interface: theme, widgets, state, async image cache, views, eframe controller
  appstore/   single binary: desktop GUI by default + clap headless CLI
database/     embedded seed catalog and runtime JSON files
app-config/   embedded default configuration
packaging/    AppRun, .desktop, metainfo, icons, build-appimage.sh
docs/         architecture, security, release notes and decisions
```

More detail: [docs/architecture.md](docs/architecture.md).

## License

MIT — see [LICENSE](LICENSE).
