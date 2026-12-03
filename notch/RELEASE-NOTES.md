Windows Custom · Notch 0.34.0 for Windows 10/11 x64.

- The AI conversation is integrated into the notch surface. The rounded inner chat container, message copy buttons, repeated sender labels, Conversations heading and persistent helper footers are removed. Text remains selectable for copying.
- The transcript fills the available pane instead of being capped inside nested scroll areas. The default 640-point window exposes 18–19 lines of chat text in the checked wide/narrow layouts; resizing reflows the reading area. No visible scrollbars are added.
- A compact composer stays at the bottom, grows for short drafts and scrolls inside a bounded area for long drafts. Enter sends, Shift+Enter adds a line. Reader position is preserved when incoming text arrives after scrolling up.
- Model and effort sit together on one toolbar. Custom model entry is inside the model picker; archive and saved-chat actions move into a small menu. Connection status details appear on hover or on the Connection page.
- The right-hand chat list has denser rows and a quiet divider instead of a separate card. Narrow notches show the chat list on demand without squeezing the transcript. PC and saved conversations share the same reading surface.
- Navigation, Overview cards and Connection spacing are more consistent. AI opens on Chat; account data, provider sign-in and existing conversations are preserved.

Use Setup.exe, or extract Portable.zip and open the top-level Notch.exe. Quit an older running copy from the tray before switching copies. Local data is preserved. This remains an early unsigned release with manual updates.

Validation: 181 passing tests and 23 native UI/check scenes, including long replies/drafts, PC/saved readers, narrow chat browsing, shorter manually sized windows, all four providers, 125%/200% display scales and 12 resize gestures. No real cloud generation, sign-in, reset redemption, clipboard/audio/power changes or installer execution was performed. Native screenshots use fixture data.
