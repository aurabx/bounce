# Changelog

All notable changes to this project will be documented in this file.

## [Unreleased]

## [1.11.4] - 2026-12-15

### Security

- Bump Next.js from 15.5.29 to 15.5.31 for the December 2026 security release (#29).

## [1.11.3] - 2026-12-11

### Security

- Reject path traversal in study UID paths (#27).
- Bump `open` to 5.4.0 and `zerovec` to 0.11.8 (#26).
- Pin GitHub Actions to commit SHAs (#26).

## [1.11.2] - 2026-12-07

### Fixed

- Fixed a Tauri security advisory that let remote pages invoke local-only commands.
- Fixed a security advisory in the bundled SQLite library.
- Fixed critical advisories in the zip library by updating the auto-updater plugin to 2.14.1.
- Fixed further security advisories in Rust dependencies, including tokio, quick-xml, plist and rustix.

### Changed

- Upgraded snafu to 0.9, base64 to 0.23, the npm uuid package to 14 and lucide-react to 1.88.
- Updated patch and minor npm and Cargo dependencies within their existing version ranges.

### Internal

- Applied rustfmt to the `aura_api`, `config` and `config_tests` modules.
- Dropped support for Node 18, which uuid 14 no longer supports.
- Updated minimatch under the lint tooling to clear npm audit advisories.

## [1.11.1] - 2026-12-04

### Fixed

- Clicking the Bounce icon in the macOS Dock now shows the main window again after it was closed.
- The Settings API key edit now has a Save button and closes after saving.

## [1.11.0] - 2026-12-04

### Added

- Settings has a new **Custom Aurabox domain** field. Paste the base URL of another Aurabox server, such as staging, to send data there. Leave it blank to use the default Aurabox server. The value must start with `https://`. Settings will not save an invalid value, and Bounce sends no requests while `store.json` holds one. Settings shows a warning while a custom domain is set.

### Changed

- The `_staging`, `_dev` and `_local` endings of an API key no longer choose a server. Bounce now uses `https://{region}.aurabox.app` unless a custom domain is set.

### Fixed

- Staging and dev API keys no longer fail the connectivity check with "Aurabox had a server error (HTTP 502)". Those keys pointed at old Platform.sh servers that are no longer in use.

### Internal

- The release workflow now copies the version's `CHANGELOG.md` section into the GitHub release notes. It fails before building if that section is missing or empty.
- The release workflow now publishes the release once every platform build and `latest.json` are uploaded. Before, it left a draft to publish by hand. Manual workflow runs still leave a draft.

## [1.10.0] - 2026-12-02

### Added

- Bounce reports its receiver details to Aura once the receiver starts listening: AE title, bound port, bind address, detected LAN address and version.
- Bounce sends the calling AE title with each study upload, so Aura can show which modality sent the study. A study keeps the first AE title it arrived with.

### Fixed

- The Settings connectivity check now shows one short message when it fails, such as "Access was refused (HTTP 401). Check the API key is correct…". Before, it could show the whole HTML error page returned by the server.
- Aurabox API errors no longer contain the raw response body. This also fixes the PACS tab, which could show a full HTML error page. Only the body length is written to the log, because a body can hold patient data and logs can be sent to remote logging.
- Log lines for failed Aurabox requests no longer include the URL query string, and newlines in response bodies can no longer forge extra log lines.
- Logs no longer contain patient names, patient IDs, birth dates or accession numbers. These values were logged during C-FIND queries, C-MOVE retrieves and uploads, and were sent to remote logging when it was on. Logs now show only whether each value was set.
- A failed WADO-RS fetch from Uhura no longer sends the response body to Aurabox in the send-failure report. The report carries only the HTTP status, and the log records only the body length.
- Bounce now refreshes the PACS list from Aurabox automatically, so newly configured modalities are accepted without clicking Refresh.
- The receiver no longer crashes at startup when the LAN address cannot be detected. The Network endpoint row shows "unavailable" instead.
- The DICOM receiver no longer ends its receive task when the local store fails while it rejects an unknown caller.
- Overlapping PACS list refreshes no longer let an older response overwrite a newer one. Refreshes now run one at a time, and each Aurabox services request times out after 30 seconds.

### Security

- Stopped sending the Aurabox API key to Better Stack with remote log records. Each record now carries a non-secret site ID instead, in the form `REGION-HASH` (for example `au-3f9a1c2b`). The hash is the first 8 hex characters of the SHA-256 of the key. Every site that had remote logging turned on should rotate its API key, because earlier versions already sent it.

### Internal

- Applied `cargo fmt` to 18 Rust source files. Formatting only, with no logic changes.
- Fixed `react-hooks/exhaustive-deps` warnings in the PACS, Settings and Tray components.
- Set `root: true` in the ESLint config, so `npm run lint` does not read parent `.eslintrc.json` files when the repo sits inside another checkout, such as a git worktree.
- Removed the Automatic-generated `AGENTS.md`, `CLAUDE.md` and `.mcp.json` from git, and added them to `.gitignore`.

## [1.9.5] - 2026-12-01

### Internal

- Bumped `cross-spawn` to 7.1.2 to address CVE-2026-137199.
- Upgraded the `zip` crate from 5.1.1 to 9.x to address a critical advisory and several related archive advisories.
- Bumped `rustls`, `rustls-webpki`, `openssl`, `h2`, `url`, `cookie`, `crossbeam-epoch`, `serde_with`, `rand`, `webpki-roots` and `zstd` to patched versions (security updates).
- Overrode the `postcss` version used by Next.js to 8.5.28 (security update).
- Bumped `source-map-js` and `postcss-selector-parser` to patched versions (security updates).

## [1.9.4] - 2026-12-01

### Internal

- Changed the release workflow to build only from `v*` tags, and to fail when a tag does not match the app version.
- Changed the release tag format from `aurabox-bounce-vX.Y.Z` to `vX.Y.Z`.

## [1.9.3] - 2026-11-10

### Fixed

- Fixed the release build failing with "Found version mismatched Tauri packages". CI installs frontend dependencies with `yarn install` and no `yarn.lock`, so the `@tauri-apps/plugin-*` packages floated to newer minors than the Rust crates pinned in `Cargo.lock`. The plugin ranges in `package.json` are now capped (`~`) to the minors the Rust crates use.
- Fixed the Linux release build failing with "duplicate file entry" for `icons/icon.ico`. The file was listed in `bundle.resources` both by name and through the `icons/**/*` glob, which newer Tauri CLI versions reject. The explicit entry was removed; the glob still bundles the icon at the same path.

### Internal

- Bumped Next.js from 15.5.26 to 15.5.29 (November 2026 security release) and aligned `eslint-config-next` to 15.5.29. The UI remains a static export (`output: 'export'`), so the patched server-side paths are not used at runtime, but the lockfile now matches the patched 15.x line.
- Bumped the `openssl` Rust crate to 0.10.78 (security update).

## [1.9.2] - 2026-09-25

### Internal

- Refreshed frontend (npm) dependencies to the latest versions within their existing semver ranges, including Next.js 15.5.26 and the Tauri JS plugins.
- Updated the `tauri-plugin-updater` (2.12.0) and `tauri-plugin-log` (2.9.2) Rust crates to match their JS counterparts, as Tauri refuses to build with mismatched plugin minor versions.

## [1.9.1] - 2026-06-09

### Fixed

- Bounce now enforces a single running instance, fixing the case where closing the window and reopening Bounce — or the "Start on login" entry firing while it was already in the tray — failed with a DICOM port conflict ("only one usage of each socket address"). Closing the window keeps Bounce alive in the system tray with the receiver running and the port bound, as intended; the problem was that launching it *again* started a second process that collided with the first on the port. The new single-instance guard makes any second launch surface the already-running window and exit immediately, so the port is never contended. This complements the existing tray-hide and graceful-shutdown behaviour rather than replacing it (AURA-2291).

## [1.9.0] - 2026-06-07

### Added

- Added a permissive mode that stores incoming DICOM files locally without forwarding them to Aurabox, supporting deployments that need to receive and retain studies without uploading.
- Added log filtering by level and module in the in-app log view, and stripped the `plugin-log` prefix from rendered lines so operator-facing logs are easier to scan.

### Fixed

- The in-app log view now shows system logs by default instead of hiding them behind a filter toggle.
- Hardened the Windows close-to-tray behaviour so closing the main window can no longer leave Bounce in a state where the process is alive with the DICOM port bound but no tray icon or window. The `RunEvent::ExitRequested` handler now treats any non-tray-initiated exit on Windows and Linux as a tray-hide regardless of whether the window has already been destroyed; if the window was torn down by a Windows close path before our preventer could run, the tray's "Show window" item now rebuilds it from config. The DICOM receiver's `stop()` also waits for the spawned listener task to actually drop before returning, so the TCP port is released before the process exits and the next launch (or autostart) can bind it cleanly (AURA-2291).

### Internal

- Documentation cleanup.

## [1.8.0] - 2026-06-02

### Added

- Added a "Start receiver on app start" setting (Settings → Startup). When enabled, Bounce automatically starts the DICOM receiver every time the app launches — including after a manual quit and restart — without the operator needing to press Start. Combine with "Start on login" for fully unattended operation (AURA-2290).
- Added a Stop button on Studies in the RETRYING state, giving operators an explicit escape from the automatic retry loop without waiting for the backoff budget to exhaust. The study transitions to FAILED with a "Retries stopped by user" message while the upload-attempt history is preserved (AURA-2294).
- The Transactions view now refreshes live as uploads progress. The transmitter emits a debounced `transactions-updated` event on each attempt claim, success, or failure, and the page updates the visible row without a manual reload (AURA-2295).

### Changed

- Bounce now rejects incoming DICOM associations whose calling AE title is not registered as a known PACS. Unknown callers receive an A-ASSOCIATE-RJ with CallingAETitleNotRecognized during negotiation instead of being silently accepted and forwarded to Aurabox (AURA-2296).

### Fixed

- Closing the window on Windows and Linux now reliably hides Bounce to the system tray instead of terminating the process. The `RunEvent::ExitRequested` handler now suppresses spurious exits on those platforms whenever no user-initiated quit is in flight and a tray-backed hidden window is still alive, so the receiver keeps running in the background as intended. The tray's Exit menu item is routed through a new `request_exit` Tauri command that explicitly marks the exit as user-initiated so it is still honoured. macOS keeps Cmd+Q semantics unchanged (AURA-2291).
- Quitting the application now gracefully shuts down the DICOM receiver and releases its TCP listener, instead of leaving the process running in the background with the port bound. The window's close button still hides the app to the background as before; only a real exit (Cmd+Q, File → Quit, tray Quit, app.exit) terminates the process. This unblocks restart-then-start cycles that previously failed with "address already in use" (AURA-2289).
- Restarting via the tray's Relaunch menu item now preserves receiver state the same way as Settings → Restart Now and the automatic-update restart: if the receiver was running before the relaunch, it is started again on the next launch. Previously only the Settings and auto-update paths persisted the running flag, so a tray relaunch left the receiver stopped after restart (AURA-2290).
- The Retry button on Studies now shows a spinner and a "Retrying…" label while the backend reclaims the study, so a click no longer looks like a no-op until the next list refresh repaints the row (AURA-2292).
- The Error column in the Transactions view (and the dashboard Recent transactions card) is now visible and always populated. The column was collapsing to near-zero width inside constrained containers and was hiding its content under `truncate`; the column now has an explicit width and renders multi-line messages legibly. The backend also substitutes a placeholder when a failure is recorded with an empty error string so FAILED rows are no longer indistinguishable from rows with no record (AURA-2293).
- The Tools page is no longer reachable in production builds. The sidebar entry is now only present when `NODE_ENV` is `development`, so the page ships only in local `make dev` builds and is hidden from end users.

## [1.7.0] - 2026-05-30

### Added

- Added a "Start on login" setting (Settings → Startup) that registers Bounce with the operating system's login items on macOS and Windows, so the application launches automatically when the user signs in and the receiver returns after a reboot.
- Added an optional automatic-update mode that restarts Bounce to apply a downloaded update without manual intervention, gated by a configurable restart time window so the service is not interrupted during busy hours. When an automatic restart occurs while the DICOM receiver is running, the receiver is started again on the next launch so the service returns to the same state.
- Added a Transactions view: a new sidebar menu item listing the upload-attempt history across all studies, with server-side pagination and free-text search (Study UID, upload ID, status, error).
- Added automatic upload retry with recovery on restart and a disk-space safety check that prevents new uploads when free space is low.

### Changed

- Replaced the dashboard study count with a status summary and a list of recent transactions.

### Fixed

- Hardened the backend against malformed input and runtime failures: DICOM UIDs are validated before building storage paths, unsupported transfer syntaxes are rejected instead of panicking, malformed config values fall back to defaults, and commands return errors rather than panicking or exiting the process.
- Surfaced storage-directory and IPC event-emit failures through error reporting instead of unwrapping or terminating the process.
- Redacted the upload token from logs.
- Surfaced event-binding failures in the UI and used stable list keys.

### Internal

- Added typed wrappers for Tauri commands and removed `ts-ignore` usages, resolving TypeScript errors across Settings, plugin-store, and studies search.
- Guarded `runningDetail` JSON parsing in the reducer and removed an empty `client-side-button.js`.

## [1.6.1] - 2026-05-30

### Fixed

- Fixed automatic updates failing with a 404 during download. The updater manifest (`latest.json`) referenced artifact filenames that GitHub rewrites on upload (spaces become dots, and the two macOS bundles gain an architecture suffix), so the download URLs did not exist. The release workflow now resolves filenames from the assets actually uploaded to the release.

## [1.6.0] - 2026-05-28

### Added

- Added server-side study search across description, patient name, patient ID, accession number, and Study UID.
- Added bulk Send and bulk Delete for selected studies, plus a Delete-all action, each guarded by a confirmation dialog.
- Added a 25/50/100 page-size selector and a click-to-copy, resizable-column Studies table.

### Changed

- Replaced the Studies card list with a compact table and corrected the pagination totals to use the backend count rather than the current page length.
- Enlarged the default window to 1280x820 and narrowed the sidebar.

### Internal

- Added a test covering the filtered pagination query.

## [1.5.0] - 2026-05-26

### Added

- Added automatic update checking against GitHub releases with silent background downloads, an in-app banner that prompts to restart when an update is ready, and a Settings card to trigger manual checks.

### Internal

- Publish workflow now signs each platform's updater artifact and assembles a `latest.json` manifest from the per-platform signatures so the Tauri updater can resolve the latest release.

## [1.4.1] - 2026-05-24

### Changed

- C-ECHO verification now polls the Aura backend for pending verifications so peer status reflects upstream results rather than only the most recent local attempt.

## [1.4.0] - 2026-05-23

### Added

- Added C-MOVE SCP so workstations can initiate retrieves through Bounce.
- Added an outbound C-STORE SCU and send pipeline for forwarding studies to remote PACS.
- Added a PACS services tab with C-ECHO verification and a local cache of configured peers.
- Added API key obfuscation in the settings UI and a connectivity verification action.

### Changed

- C-STORE send now retries transient failures by reopening the association rather than failing the whole pipeline.

### Documentation

- Documented the DICOM endpoint model and how Bounce communicates with Aurabox.
- Documented throughput limits and the dominant bottlenecks in the send pipeline.

### Build / CI

- Upgraded `actions/checkout` and `actions/setup-node` to v6 in the publish workflow.

### Internal

- Cleared a Clippy `enum_variant_names` lint on `PendingDimseCommand`, removed an orphan doc comment in C-FIND extraction helpers, and dropped a redundant closure in C-STORE SOP collection.
- Cleaned up agent configuration files and removed `.agents` / `.claude` / `.codex` directories from the git index.
- Aligned `tauri-plugin-dialog` (2.7.1) and `tauri-plugin-fs` (2.5.1) in `Cargo.lock` so the Rust crates match the resolved JS plugin versions Tauri checks at build time.

## [1.3.0] - 2026-03-13

### Added

- Implemented C-FIND SCP to proxy inbound DICOM queries to the Aura backend.
- Added DIMSE request and response traffic logging for inbound associations.
- Streamed backend logs into the app UI for real-time visibility.

### Fixed

- Fixed C-FIND response to send the command PDU before the dataset PDU, matching the DICOM standard ordering.
- Fixed DIMSE query handling to wait for complete datasets before processing requests.
- Fixed opening the log file from the app log directory.

### Internal

- Added Automatic agent project configuration and linked Claude skills to local agent skills.
- Added `bounce-release` skill for the release workflow.

## [1.2.1] - 2026-02-21

### Fixed
- Dynamically allocate Next.js dev server port to avoid `EADDRINUSE` errors when the default port is already in use.

## [1.2.0] - 2026-02-18

### Added
- Implemented PACS query support with a new DICOM C-FIND SCU workflow.
- Extended C-FIND querying to support PATIENT-level queries.
- Added automated tests for C-FIND query behavior and coverage for PATIENT-level lookups.
- Added a `Makefile` with common development tasks.

### Changed
- Added a dynamic toggle for remote logging and enabled the C-FIND PACS query command in the app flow.
- Updated developer documentation for C-FIND implementation and project agent guidance (`WARP.md` renamed to `AGENTS.md`).

### Fixed
- Corrected the log file path and aligned documentation with the actual platform log locations.

## [1.1.0] - 2025-11-21

### Added
- Integrated **shadcn/ui** component library for a consistent and modern design system.
- Added new UI components: `Button`, `Card`, `Input`, `Label`, `Badge`, `Alert`.
- Added **Heroicons** to the sidebar navigation.
- Reintroduced **Indigo** as the primary brand color across the application (buttons, active states, focus rings).

### Changed
- **UI Overhaul**:
    - Redesigned **Sidebar** with a dark theme (`slate-900`) and improved typography.
    - Updated **Dashboard** to use card-based layout for status and stats.
    - Refactored **Studies** list to use clean, card-based items with badge status indicators.
    - Improved **Settings** page layout: API Key and Storage Directory now span full width for better readability.
    - Modernized **Logs** and **Tools** pages with consistent styling.
- **Theming**:
    - Implemented CSS variables for theme tokens (background, foreground, primary, muted, etc.).
    - Switched global background to a clean slate tone.
- **Backend**:
    - Updated Rust version to `1.80`.
    - Fixed various clippy lints and warnings for better code quality.
