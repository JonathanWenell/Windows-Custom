Windows Custom · Notch 0.36.0 for Windows 10/11 x64.

- Fixed chat selection being cleared when scrolling hides an endpoint. Selection can span paragraphs, messages and code; dragging near the transcript edges scrolls it.
- Added Copy conversation to conversation options and Ctrl+Shift+C while pointing at the transcript. The complete currently loaded conversation is copied with speaker labels and Markdown/code intact. No persistent copy buttons were added.
- Internal question-reply envelopes now show readable questions and answers. Context-only records stay hidden; older exports with malformed nested IDs recover valid answers. Provider history files remain untouched.
- The AI navigation contains only centered Chat, Overview, Connection and Saved buttons on every page. The global provider menu and All AI label are removed. Provider tabs stay on the left inside Chat, alongside model/effort controls when space allows.
- Connection displays ChatGPT, Claude, OpenRouter and Local together, with independent status/actions and collapsible configuration. Editing a card preserves the Chat provider and draft. Overview and Saved keep their all-provider views.

Validation: 203 passing tests and 36 native preview/check scenes, including long replies/drafts, scrolling selection, full-conversation copy formatting, readable transport records, all-provider connections, centered navigation, narrow/wide layouts, display scales and 12 resize gestures. No real clipboard writes, paid AI generation, sign-in or installer execution was performed. Screenshots use fixture data.

Use Setup.exe, or extract Portable.zip and open the top-level Notch.exe. Quit an older running copy from the tray before switching copies. Local data is preserved. Updates remain manual.
