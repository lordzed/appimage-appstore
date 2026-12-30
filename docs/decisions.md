# Design blueprint & decisions

This file records the product blueprint and the decisions that shaped the
implementation. The locked build spec is the source of truth for requirements;
this is the working summary for contributors.

## Product blueprint

- **Audience**: Linux desktop users who want AppImages without hunting through
  release pages, and who want a human-vetted catalog.
- **Core loop**: browse → open app page → install → launch → get notified of
  updates once a day → update in place. Second loop: submit a repo → human
  reviews in the Review tab → approved app appears in Discover/Spotlight.
- **Personality**: native, quiet, modern; system-following theme; dark and light
  palettes tuned for long reading of app descriptions; no web view, no GTK
  dependency.

### Screen map

| Screen | Requirements | Content |
|--------|--------------|---------|
| Top bar (always) | navigation | Brand, Discover / Spotlight / Updates / Review tabs with badges, refresh, theme cycle, Submit app |
| Sidebar (always) | F1–F5 navigation | Search, library links (All apps, Installed, Updates, Review queue), Spotlight, category list with counts and colour dots, update-check status/version footer |
| Discover (V1) | catalog | Search/category/sort/layout controls, active filter chips, grid or list of approved apps; empty states with clear-filters |
| Spotlight (V2) | newest apps | Hero card for the newest addition and a newest-first list/cards |
| App page (F3, F4, F5) | detail | Breadcrumb/back, hero with icon, name, summary, stars, category, version, source, action row (Install / Uninstall / Open / Update), screenshot gallery opening a lightbox, Markdown description, release notes, comments form + list, info sidebar (repo, license, stars/forks, topics, release, install path, added/metadata dates) |
| Updates | F2 | Status header, Check now, stat cards, update issues, installed rows with Open / Uninstall / Update |
| Review queue | F1, human gate | Pending submission cards with metadata/screenshot/README preview, Approve / Reject actions, history with status pills and review notes |
| Modals | confirmations | Confirm install (release, asset, size), confirm uninstall/uninstall+update, Submit app form, Approve, Reject with reason |

### State & navigation

- Tabs: Discover, Spotlight, Updates, Review. Selecting an app opens its detail
  view on top of the current tab; `Esc`/Back returns. Searching or picking a
  category switches to Discover.
- Filtering/sorting/sidebar state is transient UI state, not persisted.
- Theme (`system`/`dark`/`light`) and layout (`grid`/`list`) come from config
  on launch; the theme cycle in the top bar is session-only (the service layer
  has no config-write API), layout toggling in Discover is likewise transient
  unless set in `config.json`.

## Key decisions (ADRs)

1. **Rust + egui/eframe (glow), no GTK/webview.** Satisfies one-binary,
   X11+Wayland, modern custom theming, and small footprint with no system
   toolkit dependency beyond windowing/GL libraries. Trade-off: all widgets
   (buttons, tabs, modal chrome, sidebar rows, images) are hand-painted in
   `app-ui::components` rather than using a native widget toolkit.
2. **Single binary, CLI + GUI.** `appstore` runs the GUI with no subcommand and
   exposes every operation headlessly for tests, CI, scripting and for verifying
   core logic on non-Linux hosts. Both paths use `AppService`.
3. **JSON storage, embedded seeds.** `database/*.json` and
   `app-config/config.json` are human-editable and diffable. The curated catalog
   and default config are compiled in; runtime files are created if missing.
4. **Synchronous core + worker threads in the UI.** Keeps `app-core` simple and
   testable without async runtimes; the UI never blocks on network/disk.
5. **Metadata fetched once at submission time.** The catalog stores the fetched
   metadata so the app is fast/offline-friendly; refreshing metadata means the
   upstream review flow or release updates for installed apps. This matches F1.
6. **Human approval is mandatory.** No automatic publish path exists. Review
   lives in its own tab and in CLI `approve`/`reject`.
7. **Local-only comments.** No comment backend; stored in `comments.json`,
   rendered as plain text. Trade-off: comments are not shared between machines.
8. **Once-a-day update checks keyed to UTC date.** Simple, predictable,
   no background daemon: the check runs on first launch of the day when apps are
   installed and `check_updates_on_startup` is true, plus on manual refresh.
9. **Install layout and naming.** Managed AppImages go to a single apps
   directory as `<id>-<version>.AppImage`; uninstall is path-validated. Updates
   replace in place atomically after ELF validation.
10. **No custom icon font.** Unicode glyphs and shape-painted marks keep the
    binary self-contained; app icons come from repository metadata and
    screenshots are fetched lazily.
11. **Dependency-free Markdown renderer.** Avoids pulling a parser+HTML stack;
    supports the subset present in README/release notes and guarantees links are
    only opened for http(s).
12. **Pinned dependencies and workspace lints.** Reproducible builds;
    `unsafe_code = "forbid"`, clippy correctness denied, `cargo fmt`/`clippy -D
    warnings` enforced in CI.
13. **AppImage packaging with linuxdeploy/appimagetool in CI.** The only
    practical way to produce a trustworthy Linux AppImage when development
    happens on Windows; the script is runnable locally on Ubuntu too.
14. **Version strings normalised for display.** Upstream tags mix `v1.2.3` and
    `1.2.3`; helpers add exactly one `v` where labels need it and strip it for
    file names.
