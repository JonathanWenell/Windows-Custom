Windows Custom · Notch 0.38.0 for Windows 10/11 x64.

- Fixed stale local chats when provider logs exceed the read limit. The reader now loads the recent end of the file instead of its oldest section, with a bounded 200-message / 1 MiB reading window.
- Visible PC conversations check for changes about every two seconds. Appended records are read incrementally; unfinished records are retried, edited message IDs update once, and truncated/replaced logs reload safely. Tool events and reasoning remain excluded.
- Updates follow while reading at the bottom. Reading older text or copying a selection preserves the current snapshot and offers Show latest. A reader refresh control reloads the conversation; sidebar Refresh now reloads the selected chat too. Background completion does not switch the selected page.
- Progress/commentary updates fold into an Activity section with readable bullet entries. Completed replies stay separate, with native Markdown headings, bold text, lists, syntax-coloured code and highlighted links. Continuing in Notch carries the conversation without progress chatter.
- New Notch replies use consistent Markdown guidance across providers, while respecting the requested format. Browsing history never triggers model generation or rewrites original provider files.

Validation: 210 passing tests and 42 native preview/check scenes, including oversized logs, incremental/partial records, edited IDs, truncation, deferred updates, refreshing the open reader, grouped activity, structured replies, narrow/wide layouts, display scales and 12 resize gestures. A read-only check of the reported conversation recovered the latest user request and recent reply, including bold/list structure. No paid AI generation, provider sign-in or installer execution was performed. Screenshots use fixture data.

Use Setup.exe, or extract Portable.zip and open the top-level Notch.exe. Quit an older running copy from the tray before switching copies. Local data is preserved. Updates remain manual.
