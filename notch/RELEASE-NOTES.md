Windows Custom · Notch 0.37.0 for Windows 10/11 x64.

- Raw image attachment records now render as labelled local previews. Temporary, moved, unsupported or oversized pictures show a compact unavailable attachment instead of markup and paths. Literal examples inside code are preserved.
- Preview decoding runs on a bounded background worker with a small memory cache. It uses local user image references only, never downloads remote images and never sends attachment bytes to AI automatically. Clicking an available thumbnail opens the original image.
- Conversation copying keeps image labels while omitting internal markup and local image paths. User text surrounding attachments and conversation titles remain readable.
- Estimated token values now show one consistent dollar amount across totals, providers and projects. Provider estimates take precedence; otherwise known usage is valued at supported base rates. Ranges and trailing plus signs are removed. Coverage and pricing uncertainty remain separate from the number; reported API spend stays separate from token-value estimates.

Validation: 206 passing tests and 39 native preview/check scenes, including available/unavailable images, narrow image layouts, one-number estimates, structured chat, all-provider connections, centered navigation, display scales and 12 resize gestures. No real clipboard writes, paid AI generation, sign-in or installer execution was performed. Screenshots use fixture data.

Use Setup.exe, or extract Portable.zip and open the top-level Notch.exe. Quit an older running copy from the tray before switching copies. Local data is preserved. Updates remain manual.
