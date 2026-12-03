Windows Custom · Notch 0.30.0 for Windows 10/11 x64.

- A quieter AI Overview with provider-specific limits, model usage, daily activity and reported reset credits.
- ChatGPT's bundled Codex engine is detected from Windows app packages, even when Notch is opened from Explorer. Current npm and per-user installations are supported too.
- Existing sign-in is checked and reused. Compatible engines supply live account limits, daily token activity and models through read-only account requests.
- Each provider keeps its own model list, conversation and usage. Use ChatGPT, Claude Code, OpenRouter, Ollama or a local OpenAI-compatible server.
- Cleaner connection status, an executable picker and a connected-model selector in Chat.

The selected connection is checked once on opening AI; later refreshes are manual. No automatic prompts, sign-in or reset-credit consumption. Unsupported data stays unavailable rather than being estimated. Aggregate Notch usage is kept only for this run; conversations stay in memory.

Use Setup.exe, or extract Portable.zip and open the top-level Notch.exe. Quit an older running copy from the tray before switching copies. This remains an early unsigned release with manual updates.

Validation covers automated tests, native previews and a read-only connection check using the installed desktop engine without a terminal PATH. Paid generation, reset redemption, provider sign-in and fresh-profile installer execution were not performed.
