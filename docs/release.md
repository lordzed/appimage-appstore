# Release, packaging & rollback

## Versioning

- Semantic-ish `MAJOR.MINOR.PATCH`, starting at `0.1.0`. The version lives in the
  workspace `Cargo.toml` and is inherited by all crates; the binary reports it
  in the sidebar, `appstore --version` and `appstore status`.
- Release tags are `vX.Y.Z`. The tagged commit must be green on CI.
- Catalog data changes are normal commits; individual app updates come from the
  upstream release feed, not from new store releases.

## Supported launch target

| OS | Format | Build command | Signing | Metadata | Update mechanism | Install test |
|----|--------|---------------|---------|----------|------------------|--------------|
| Linux (Ubuntu 22.04+, x86_64, X11 + Wayland) | AppImage | `packaging/build-appimage.sh` | Not required (no signing key; users may verify the SHA-256 printed by CI) | `.desktop`, AppStream metainfo, hicolor icons, `AppRun` | Replace with a newer AppImage; installed apps are updated in place by the store | Run the AppImage, open Discover, inspect an app page, run `--version` and `status` |

Windows, macOS, web and mobile are not launch targets for this version.

## Artifact

- `dist/appimage-appstore-<version>-x86_64.AppImage` (produced by
  `linuxdeploy` + `appimagetool`).
- Contains `usr/bin/appstore`, `AppRun`, desktop entry, metainfo, icons
  32–512 px plus top-level icon, and the libraries linuxdeploy bundles.
- Size budget: aim for ≤ 35 MB; the release binary is stripped, LTO-thin and
  panic-abort.
- The catalog and default config are embedded in the binary; nothing else needs
  to ship.

## Release checklist

1. `cargo fmt --all -- --check`
2. `cargo clippy --workspace --all-targets -- -D warnings`
3. `cargo test --workspace`
4. Bump `version` in the workspace `Cargo.toml`; update `X-AppImage-Version` in
   `packaging/appimage-appstore.desktop` (the build script also patches the
   packaged copy) and add a `<release>` entry in the metainfo.
5. Update `README.md`/`docs/` for user-visible changes.
6. Commit, tag `vX.Y.Z`, push the tag.
7. CI builds the AppImage and attaches it to the GitHub release. Verify the
   artifact name/version and download it once.
8. Install test on a clean Ubuntu 22.04 x86_64 VM (X11 and, if available, a
   Wayland session):
   - `chmod +x appimage-appstore-*.AppImage && ./appimage-appstore-*.AppImage --version`
   - `./appimage-appstore-*.AppImage status` (uses real user dirs; use `--root`
     for an isolated check)
   - launch the GUI, browse Discover/Spotlight, open an app page, submit a repo
     (it must appear only in Review until approved), approve it, install/uninstall
     one small app, post a comment, toggle the theme.
9. Run `./appimage-appstore-*.AppImage --root /tmp/appstore-smoke status` to
   confirm the CLI works from the bundled binary.

## Rollback plan

- **Bad store release**: delete the GitHub release/tag (or mark it
  pre-release), revert the bump commit, and re-tag the previous green commit as
  the next patch version if a fix is needed. Users can keep using the previous
  AppImage; nothing auto-updates the store binary itself.
- **Bad catalog entry**: edit `database/apps.json` (or reject/hide the entry),
  ship a patch release. Because installations are per-user files under
  `~/.local/bin`, users can uninstall the app from the Updates tab or remove the
  AppImage manually.
- **Bad submission approval**: remove the app from `apps.json` in a patch
  release; submissions history keeps the audit trail.
- **User data compatibility**: JSON files are plain and additive. A new version
  must read older files with defaults for missing optional fields
  (`#[serde(default)]`); no destructive migrations.

## CI

`.github/workflows/ci.yml`:

- `checks`: Ubuntu 22.04, installs windowing/GL headers, runs formatting check,
  clippy with warnings denied, and the workspace test suite.
- `package-appimage`: after `checks`, runs `packaging/build-appimage.sh`,
  verifies the artifact exists, uploads it as a workflow artifact, and on `v*`
  tags attaches it to the GitHub release.

`.gitlab-ci.yml` mirrors the same pipeline on GitLab (default branch, merge
requests and `v*` tags): a `check` job runs formatting, clippy and tests, then
`package_appimage` builds the AppImage and exposes
`dist/appimage-appstore-*-x86_64.AppImage` (plus a stable
`dist/appimage-appstore-x86_64.AppImage` copy) as downloadable job artifacts
for 30 days. On `v*` tags, `release_appimage` creates a GitLab Release whose
asset link downloads the built AppImage.

GitLab CI requires shared runners to be enabled for the project
(**Settings → CI/CD → Runners**).

Local Windows development is supported for code/tests (`cargo test` works;
the app window can be launched on Windows for UI work), but the AppImage itself
must be produced on Linux (CI or an Ubuntu 22.04 machine).
