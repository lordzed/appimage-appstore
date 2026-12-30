# Architecture

AppImage Appstore is a three-crate Cargo workspace. The binary is a native
Rust + `egui` desktop app (eframe with the glow renderer, X11 + Wayland) with a
clap-based headless CLI that drives the same service layer.

```text
appstore (bin)  ──►  app-ui (egui screens, controller)  ──►  app-core (no UI)
      │                                                            │
      └──────────────── headless subcommands ─────────────────────┘
                                                                   │
                        JSON files in data/config dirs  ◄──────────┘
                        HTTPS to github.com / gitlab.com / asset hosts
                        
```

## `crates/app-core`

No GUI dependencies. Everything is synchronous; the UI runs blocking calls on
worker threads.

| Module | Responsibility |
|--------|----------------|
| `model.rs` | Serialisable domain types: `AppEntry`, `Release`, `ReleaseAsset`, `RepoSource`, `Submission`, `Comment`, `InstalledApp`, `InstalledStore`, `UpdateReport`, `UpdateIssue`, `CATEGORIES`, normalisation helpers. |
| `config.rs` | `Config` loaded from `app-config/config.json`; embedded defaults via `include_str!`. Validates API base URLs, download cap, theme/layout values. |
| `paths.rs` | `AppPaths::discover()` (XDG dirs + env overrides) and `AppPaths::rooted(dir)` (repo layout). |
| `store.rs` | Low-level JSON read/write (`write_text_atomic` via temp file + rename), embedded seed catalog `database/apps.json`, layout creation. |
| `service.rs` | `AppService` — the single façade used by UI and CLI. Holds paths, config, and a file-write mutex; every mutation clones the service handle into a background thread and returns a fresh `CatalogSnapshot`. |
| `http.rs` | Thin `ureq` wrapper with timeouts, size limits, status handling and HTTPS enforcement helpers. |
| `metadata.rs` | Repository URL parsing/validation, GitHub & GitLab API calls, README fetching, image extraction, badge/link filtering, markdown cleaning, category heuristics, x86_64 AppImage asset selection, semver comparison. |
| `update.rs` | Semantic-ish version comparison (`v` prefix tolerant, numeric segments, fallback string compare) and update check orchestration. |
| `platform.rs` | `launch_appimage`, `open_url`, `open_folder` — desktop integration without shell injection. |
| `logger.rs` | Append-only log file in the log directory plus `tracing`-free simple helpers. |
| `error.rs` | `thiserror` error enum with user-facing messages. |

### Data model on disk

```text
database/apps.json         approved catalog (seeded, mutated only by approvals)
database/submissions.json  [{ id, source_url, source, metadata, submitted_at, category, notes,
                              status: "pending"|"approved"|"rejected", review_note, reviewed_at }]
database/comments.json     [{ id, app_id, author, body, created_at }]
database/installed.json    { last_update_check: "RFC3339"|null,
                             apps: [{ app_id, name, version, path, installed_at, size_bytes,
                                      update_available, latest_version }] }
app-config/config.json     user settings
logs/appstore.log          append-only activity log
apps/ (or apps_dir)        installed `<id>-<version>.AppImage` files
```

`last_update_check` is a UTC timestamp; the once-a-day rule compares its UTC
calendar date to today. `check_updates_on_startup` in config controls the
automatic check (default `true`).

## `crates/app-ui`

| Module | Responsibility |
|--------|----------------|
| `theme.rs` | Hand-built dark and light palettes (`Palette`), egui `Style`/`Visuals` application, deterministic category and icon-tile colours. System mode follows the desktop's dark/light preference reported by egui. |
| `components.rs` | Hand-painted widget vocabulary: buttons (primary/secondary/danger/ghost), pills, badges, cards, list rows, sidebar rows, search box, tabs, brand mark, image painting with cover-fit, empty states, callouts. |
| `images.rs` | `ImageCache` — background-thread image fetch/decode with bounded size, egui texture upload, placeholder/failed states. |
| `state.rs` | Transient UI state (`UiState`), tabs, sort options, toasts, modal state, lightbox, in-flight keys, `Action` enum and `ViewCtx` passed to each view. |
| `views/browse.rs` | Discover: filter/sort/layout controls, active filter chips, card grid or list. |
| `views/spotlight.rs` | Newest apps: hero card for the latest addition + timeline of recent additions. |
| `views/detail.rs` | Dedicated app page: breadcrumb, hero with icon/stars/category/version, install/uninstall/open/update actions with busy states, screenshot gallery + lightbox, rendered description, release notes, local comments, info sidebar. |
| `views/markdown.rs` | Dependency-free Markdown renderer for descriptions and release notes: headings, bullets, numbers, quotes, fenced code, rule, inline bold/code, clickable https links; non-http(s) targets are shown literally and never opened. |
| `views/updates.rs` | Update overview: stat cards, issues callout, installed app rows with Open / Uninstall / Update actions, check-now button. |
| `views/review.rs` | Human review queue: pending submissions with metadata preview and Approve / Reject, plus history. |
| `views/modals.rs` | `egui::Modal` dialogs: confirm install, confirm uninstall, confirm update, submit app, approve, reject. Keeps inline validation errors. |
| `views/overlays.rs` | Full-screen lightbox (keyboard navigation, backdrop click) and toast stack. |
| `app.rs` | `AppStoreApp` (eframe `App`): owns `AppService`, snapshot, `UiState`, `ImageCache`; draws top bar/sidebar/central panel; spawns worker threads for network/disk jobs and applies job results; keyboard shortcuts; theme cycling. |

### Threading model

- The UI thread only reads snapshots and never blocks on network or disk
  copies. `Action`s raised by views are queued while drawing and applied after
  the frame.
- Jobs (install, uninstall, update, open, update check, submit, approve,
  reject) run on named `std::thread` workers, each sending one `JobMsg` back
  through an `mpsc` channel and requesting a repaint.
- `in_flight` keys (`install:<id>`, `uninstall:<id>`, `update:<id>`,
  `update-check`, `submit`, `approve:<submission>`, `reject:<submission>`)
  prevent duplicate concurrent operations; buttons show busy states.
- Comments are local and fast, so they are applied synchronously so validation
  errors appear immediately.
- Image fetching has its own worker threads inside `ImageCache`.

## `crates/appstore`

Clap CLI. With no subcommand it starts the GUI (`app_ui::run`). With a
subcommand it opens `AppService` and prints human-readable text or `--json`
output. Exit code is `0` on success and `1` on error (message on stderr).

## Runtime paths

| Purpose | XDG location | Env override | `--root` layout |
|---------|--------------|--------------|-----------------|
| Data | `~/.local/share/appimage-appstore` | `APPSTORE_DATA_DIR` | `<root>/database` |
| Config | `~/.config/appimage-appstore` | `APPSTORE_CONFIG_DIR` | `<root>/app-config` |
| Logs | `~/.local/state/appimage-appstore/logs` | `APPSTORE_LOG_DIR` | `<root>/logs` |
| Apps | `~/.local/bin` (or `config.apps_dir`) | `APPSTORE_APPS_DIR` | `<root>/apps` |

`--root` implies root mode (the config's `apps_dir` is ignored in favour of
`<root>/apps`) so test and CI runs never touch real user data.

## Rendering and input

- `eframe::run_native` with `ViewportBuilder`: title, app id
  `appimage-appstore`, default 1280×820, minimum 980×640, embedded 128 px PNG
  window icon.
- Keyboard: `F5`/`Ctrl+R` refresh catalog + update check, `Ctrl+F` search,
  `Ctrl+1..4` tabs, `Esc` back (when no modal/lightbox/text field), arrow keys
  and `Esc` in the lightbox, `Ctrl+Enter` posts a comment from the body field.
  Modals handle `Esc`/backdrop internally; the submit dialog cannot be dismissed
  while a submission is in flight.
- All controls are ordinary egui widgets or `ui.interact` hit areas, so mouse
  and keyboard focus work natively; tooltips are drawn via egui's tooltip layer.
