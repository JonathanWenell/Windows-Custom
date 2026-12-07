# Building a local release

Notch is a native Rust app. Users do not need .NET or a browser. The packaging tool uses .NET SDK 8 or later on the build machine.

The release identity is `NotchDesktop`, Windows x64, channel `stable`. Keep the identity unchanged between versions. The app version comes from Cargo.toml.

1. Install the Rust/MSVC build tools. Build-Rust.ps1 also recognizes this workspace's local toolchain.
2. Install the pinned packaging tool in a local tool folder: `dotnet tool install vpk --version 1.2.161 --tool-path ../work/velopack`.
3. Run `./Build-Rust.ps1 -Test`, then `./Release.ps1`. Use `-VpkPath` for another local vpk.exe location, or `-OutputDirectory` to choose an output folder.

Release.ps1 builds the app and stages only the executable, launcher, README and changelog. It generates a per-user Windows installer, portable ZIP, full update package, release feed and SHA-256 list. The installer creates a Start menu shortcut. It does not enable Windows startup.

## Personal data and recovery

Portable: `NotchData` beside Notch.exe. Installed: `%LOCALAPPDATA%/Notch/UserData`, outside Velopack's `%LOCALAPPDATA%/NotchDesktop` installation. Backups are in a sibling `NotchBackups` folder. Uninstalling or replacing application files does not remove that separate installed data folder.

Settings > About can create a consistent backup on the storage worker, open the data folder or import a portable folder/backup. Import waits for the current process to exit before touching storage. It validates the source, copies into staging, validates that copy, backs up current data and commits by directory rename. Both the source and previous data directory are retained. If the commit fails, it attempts to restore the previous directory and reports recovery paths if that fails.

Backups keep history.enc encrypted with Windows DPAPI. They open only under the same Windows user/profile with working DPAPI keys. Settings and saved PNG images are ordinary local files, as they are in normal storage. File-shelf entries remain references; original files are never copied. Reparse points inside the data being copied are rejected. Incomplete staging folders are not presented as completed backups.

Notes/notes.enc, Calendar/calendars.enc and Transfers/history.enc are also encrypted and included in backup/import validation. Calendar subscriptions cache their last fetched events; their private source links live separately under Connections and are excluded from backups. Download links are held only for queued/running jobs, never stored in transfer history. Transfer destination files are not included in Notch data backups. Notes flush the latest revision before backup/exit. Transfer jobs cancel on normal exit; interrupted jobs are marked as such after restart, rather than silently resumed. An abrupt process/OS termination can leave an identifiable .notch-*.part file in the chosen destination folder.

To recover, choose Import data in About and select a completed backup. Quit any other Notch copy first. Running timers and Keep awake state are intentionally not restored.

## Update checks in 0.28

The compiled default feed is the latest public release in JonathanWenell/Windows-Custom. About > Check for updates reads its releases.stable.json. Check release folder supports a selected local output folder too. The reader compares semantic versions, ignores other app IDs, delta packages and prereleases, and never offers a downgrade.

To change hosts, set the build-time NOTCH_UPDATE_FEED to an HTTPS base address containing releases.stable.json, then rebuild. Environment variables at runtime cannot redirect it. Checks are explicit, run on a worker and time out after eight seconds. No background polling or persistent user identifier is sent. The app reads release metadata only; it never downloads an update package, applies an update or opens remote release-note content. Velopack's automatic apply-at-startup behavior is explicitly disabled.

The hidden diagnostic `Notch.exe --check-release-folder PATH --report report.json` exercises the real feed reader without opening the notch or starting clipboard/audio/power services.

## Before enabling installation from the app

This build and installer are unsigned. The SHA-256 file detects changed artifacts only when obtained through a trusted channel; it is not publisher authentication. No signing key, certificate or public release service has been configured.

Next release work: decide the owned release host; sign Windows artifacts and pin a release-verification public key; verify a signed manifest and downloaded package; create a backup before applying; add download/cancel/progress and an explicit restart action; then test interrupted downloads, bad signatures and a recovery install on a separate Windows profile. Add opt-in background checks and beta switching after those paths work. Do not turn automatic installation on merely by setting a feed URL.

Release.ps1 only builds local files. It does not publish to GitHub or any other service.

The repository's Notch Windows release workflow publishes the packages after tests, a release build and Verify-Release.ps1 pass. It uses GitHub's repository-scoped token and needs no personal access token in the source. Action versions are pinned by commit. Existing versioned releases are kept; bump Cargo.toml for a new release. No history, images, API keys, data directories or development caches belong in source commits or release assets. AI.md describes optional provider connections; tests must use mock servers or isolated fixtures, not paid generation or account sign-in.
