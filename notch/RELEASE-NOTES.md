Windows Custom · Notch 0.35.0 for Windows 10/11 x64.

- AI chat fills the notch, with a pinned compact composer, no transcript container or message copy buttons, and no repeated helper footers. Model/effort controls adapt to the available width; the sidebar uses readable two-line conversation names.
- Replies render structured Markdown, selectable syntax-coloured code, tables, lists and highlighted links. Colouring stays off the UI thread; streamed unfinished code fences remain readable.
- Local conversations use provider titles or meaningful prompts instead of session identifiers. PC and saved readers share the same presentation.
- Overview combines connected AI providers, colour-coded quotas, activity and observed model tokens. Independent background account checks preserve the current chat and drafts. Provider details retain current-chat and specific-chat scopes.
- Usage calculations distinguish reported API spend, provider estimates and current list-rate token value. Resumed/forked histories are deduplicated; independent sessions remain separate. Cached reads/writes, speed and context tiers are accounted for when known. Missing categories show ranges, and incomplete or unpriced history stays visible.

Use Setup.exe, or extract Portable.zip and open the top-level Notch.exe. Quit an older running copy from the tray before switching copies. Local data is preserved. Manual updates remain available.

Validation: 198 passing tests and native preview checks for reading space, Markdown/code, combined usage, all providers, narrow/wide layouts, display scales and resizing. Read-only local account checks found working ChatGPT/Claude connections and readable indexed titles. No paid generation, reset redemption or installer execution was performed. Screenshots use fixture data.
