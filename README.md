# Windows Custom

A Windows customization project. The first module is **Notch**: a small native Rust companion at the top of your screen.

[Download the latest release](https://github.com/JonathanWenell/Windows-Custom/releases/latest) · [Notch source](notch/) · [AI setup](notch/AI.md)

## Notch

Music controls, clipboard and screenshot history, a file shelf, timers, search, notes, calendar and transfers. Keep the compact island attached to the screen edge or make it float, resize it by dragging, choose hover or click to expand, and choose what appears on it.

- **Conversation tools:** Ctrl+F finds text in the loaded chat. Right-click a message to edit/resend, retry a reply or compare two models. Edit/retry saves the previous version to encrypted Saved chats before requesting a new reply; comparisons have separate model/effort controls and can be saved independently.
- **Quick Notes:** a persistent, encrypted scratchpad with checklists, pinned notes and recently deleted recovery. Search titles, text and checklists with Ctrl+F; Ctrl+N starts a note. Preview rows and list/back navigation fit small notches; wide layouts keep the browser beside an open editor. Notes autosave locally; the Home block opens the note it displays.
- **Calendar:** import an `.ics` file or add a private HTTPS/webcal subscription. Recurring meetings, local time zones and occurrence exceptions feed an agenda, meeting countdown and Join action. The optional Home block shows the next timed event. This uses calendar feeds, rather than Google/Outlook account sign-in.
- **Transfers:** start HTTP(S) downloads or file copies in Notch. Real byte progress appears on the compact island and optional Home block. The transfer page shows measured speed and an ETA when size is known; downloads use safe server-suggested filenames. Cancel queued/active jobs, then open a finished file, show its folder, move it or add it to the shelf. Existing files are kept under numbered names. Only transfers started in Notch are monitored.

- **Your island:** optional track title, artwork, previous/play-pause/next, battery and clock. The compact notch fits enabled items, measures short titles and truncates long ones; expanded clock and battery are separate choices. Island settings offer size presets, height steps, title-space control and drag resizing.
- **Your layout:** choose Cards, Stack, Wide or Board in Settings > Home. Move blocks across preset spaces with grip-only dragging; all four presets remember their positions. Add AI, Files, Search, Battery, Clipboard, Timer, Notes, Calendar and Transfers blocks. All Tools keeps every page reachable when the quick-access row fills up.
- **AI:** an integrated conversation surface with a full-height transcript, a centered reading column, adjustable 13–18 point type and a right-hand chat sidebar. User bubbles fit their text; open replies have clear paragraph/list spacing. Model/effort controls live inside the pinned composer, which stays editable during a reply. Jump to latest resumes following after reading older messages. Centered AI navigation stays consistent across pages; left-aligned Chat provider tabs replace the global dropdown. Connection shows all providers together. Selection survives scrolling, with a Copy conversation menu action for the complete loaded transcript. Structured Markdown, selectable syntax-coloured code, tables and highlighted links make replies readable. Conversation titles come from provider metadata or meaningful prompts. PC conversations load recent messages and follow appended history while open, preserving scrollback/selections behind Show latest. Progress updates fold into Activity; finished replies retain their Markdown. Local user image records show bounded previews with graceful unavailable placeholders. Usage estimates show one amount, with coverage and uncertainty explained separately. Overview combines connected providers with consistent colours; reported spend and estimated token value have separate scopes and explicit coverage. The chat list opens on demand in narrow notches. Overview, Connection and encrypted Saved chats remain one click away. Browse local Claude Code/Codex chats or import conversation JSON exports for web/desktop history. Choose Codex, Claude Code, OpenRouter, Ollama or a local OpenAI-compatible server. Use your own account, key or local model. ChatGPT’s bundled Codex engine is detected from Windows packages. Switch between Notch-chat, account and specific-account-chat usage. Live limits, daily activity and reset credits appear when reported, with explicit reset use. Known API-equivalent cost estimates show their coverage separately from subscription billing; unavailable data is not guessed.
- **Quiet by default:** track-change popups are off. Other activity notices are optional. Set the hide delay to 0 seconds for immediate closing on pointer leave.
- **Local essentials:** history is protected with Windows DPAPI. Saved images, file references and settings stay on the PC. Click a saved image once to copy it; confirmation uses spare header space. AI connections are optional and receive only messages you send.
- **Playback:** immediate seek previews, keyboard seeking and short-track amplitude timelines. Streaming waveforms build from the local app as it plays; right-click the timeline to analyze a matching local audio file for a full waveform. Known tracks up to 8 minutes only; longer videos skip waveform work.
- **Utilities:** Keep awake, microphone mute, capture/snip, Windows lock and Lock & screen off. The compact Keep awake icon can turn its hold off. Home players show track time remaining. The last action keeps the PC running; it does not call suspend or shutdown.
- **Recovery:** backup/import and a data folder outside installed app files. Manual update checks; automatic update installation is disabled.

This is an early, unsigned build for Windows 10/11 x64. It needs a working OpenGL graphics driver. No .NET runtime, browser, server or account is required for the local notch features. Optional cloud AI has its own accounts, usage limits and privacy terms. See [AI.md](notch/AI.md) for what each adapter can report.

## Run

Use the per-user **Setup.exe** installer, or extract **Portable.zip** and open the top-level **Notch.exe**. Quit an older running copy from its tray menu before switching between installed and portable copies.

Portable data stays in `NotchData` beside the top-level launcher. Installed data uses `%LOCALAPPDATA%/Notch/UserData`, outside the installation. To move from portable to installed, open Settings > About > Import data and choose the old NotchData folder. It is validated and copied; the source is kept and current data is backed up first. AI credentials are set up separately and are not imported.

`Ctrl+Alt+N` reveals a hidden notch. `Ctrl+Alt+Space` opens search. Quit is in the tray menu. Global shortcuts can be changed in Settings; the reveal recovery shortcut remains reserved.

## Build

Install Rust for `x86_64-pc-windows-msvc` and the MSVC C++ build tools/Windows SDK.

```powershell
./notch/Build-Rust.ps1 -Test
./notch/Build-Rust.ps1
```

The executable is written to `notch/portable-rust/Notch.exe`. `./notch/Run.cmd` opens a local build. Build and packaging details: [RELEASING.md](notch/RELEASING.md).

The release workflow tests and builds Windows x64, packages an installer/portable ZIP, verifies archive contents and hashes, then publishes a versioned GitHub release. Normal source uploads exclude personal data, build caches and credentials. Release assets include the feed consumed by manual update checking. Bump Cargo.toml before publishing a new version; the workflow does not overwrite an existing versioned release.

## Scope and verification

The app's Windows integrations are separate from its presentation. Most automated tests use fake media/power providers and isolated data. Native UI previews are app-owned fixtures; a preview is not a real provider sign-in, paid generation, physical display-off check or installer test on a fresh Windows profile. Treat this as an early personal desktop utility.

The project takes interface inspiration from [Dynamic Island](https://dynamicisland.dev/) and [Vorssaint](https://vorssaint.com/). Its Rust implementation and assets are separate; it is not affiliated with either project or Apple.
