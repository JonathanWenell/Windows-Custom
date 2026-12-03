Windows Custom starts with Notch, a native Rust desktop companion for Windows 10/11 x64.

0.28.1 fixes focus handoff: switching from the AI draft to another app now lets the notch collapse and hide normally, without losing the draft.

- Track-change popups are off, including when upgrading an existing copy.
- Optional click-to-expand. Hover can still reveal a hidden compact notch.
- Customize the small island's title, artwork, playback buttons, clock and battery in Settings > Island.
- All Tools provides a complete page overview while keeping quick access and utility buttons.
- A combined AI panel with Chat, Usage and Connections: Codex, Claude Code, OpenRouter, Ollama and local OpenAI-compatible servers.
- Reported tokens, provider limit snapshots and OpenRouter budgets. Unavailable data is labelled rather than guessed.
- Backup/import, separate installed data storage, manual release checks, a per-user installer and a portable ZIP.

Use the **Setup.exe** installer, or extract **Portable.zip** and open the top-level **Notch.exe**. Quit an older running copy from its tray menu before switching between portable and installed copies. Import portable data from Settings > About if needed.

This is an early, unsigned release. Windows may show an unknown-publisher prompt. Provider chat adapters require your own account, key or local server. Codex and Claude need their current command-line apps installed; sign-in opens their own window. No AI account is bundled. No automatic update installation is enabled.

Tests use local fixtures and mock provider responses; paid provider generation and installation on a separate Windows profile were not exercised. See the repository README and AI.md for setup and limits.
