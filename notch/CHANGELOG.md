0.42.0 · A clearer utility space

- Notes now has a preview browser with pinned/recent groups, a clear selected row and an open writing surface. Wide layouts keep the list beside the editor; narrow layouts use list/back navigation. Note text and checklists share one scroll surface with the new-item field kept in place. Pin/delete actions move to compact controls.
- Calendar features the next meeting once, with a date badge, clear countdown and primary Join action. The agenda continues with later events and retains other recurrences/calendars. Source, refresh and add actions share a compact toolbar.
- Transfers groups active jobs and recent files, with All/Active/Finished filters. Smaller file rows retain measured progress/rate/ETA, direct Open and a menu for folder/move/shelf actions. Warnings stay readable without expanding every row.
- AI comparison uses paired model/effort selectors, clearer reply headings and a quiet divider between answers. Empty result panels are hidden while configuring. Short windows can scroll the configuration.
- Shared vector controls provide consistent pointer-down, hover and keyboard-focus feedback without scaling text. Empty states, short panes and populated Home layouts are included in native checks.

0.41.0 · Everyday refinements

- Quick Notes searches titles, text and checklists with cached results. Ctrl+F focuses search, Ctrl+N creates and focuses a new note, and the Home block opens the pinned/recent note it displays. Completed checklist text is quieter.
- Chat search updates its count in the same frame, supports Ctrl+G/Ctrl+Shift+G and retains focus on Enter. Escape closes search or editing before collapsing the notch and restores writing focus. Large chats cap search at 10,000 matches across the whole transcript; narrow controls reserve space for the count.
- Transfers use safe server-suggested filenames, including UTF-8 filenames and quoted semicolons. Completed records show the actual conflict-resolved filename. Measured speed and ETA appear while running, with a smoother progress bar that respects reduced motion.
- If a move saves a copy but the source changes or cannot be removed, the result stays accessible with a clear warning. Both files are kept. File-open failures are reported, and empty-file completion shows a full indicator.
- Calendar day headings use Today/Tomorrow. Twelve-hour agenda times have dedicated space, subscription actions show their current state, and finished meetings leave the next-meeting slot immediately. Shallow Home calendar blocks retain countdown and Join; the block opens the agenda without stealing the Join click.
- Native checks include populated Home blocks in all layouts, shallow calendar placement, short panes, note search, transfer warnings and AI search/editing.

0.40.0 · Conversations and everyday tools

- Added in-chat find with highlighted matches, Unicode-safe ranges and next/previous navigation. Search covers rendered text, code and tables, including opened PC/saved chats.
- Added edit/resend and reply retry. The original conversation and unsent draft are saved as an encrypted earlier version before branching. Save failures preserve the conversation and do not send a request.
- Added explicit two-model comparison with independent model/effort choices, streaming results, per-model errors/cancellation and separate encrypted saves. Comparison usage stays separate from the current chat.
- Added Quick Notes: encrypted autosave, checklists, pins, recently deleted recovery, optional Home block and backup/import support.
- Added Calendar: ICS file imports, private HTTPS/webcal subscriptions, recurring meetings, timezone/DST handling, exclusions and moved/cancelled occurrences. The agenda and optional Home block show a countdown and supported HTTPS meeting join links. Last good subscription events remain available after refresh failures.
- Added Transfers for downloads and file copies started in Notch: serial queue, actual byte progress, compact island indicator, completion actions, cancellation and optional Home block. File conflicts get numbered names; moves remove the source only after a complete copy. Downloaded-file zone metadata is written/preserved on Windows filesystems that support it.
- New Home blocks are opt-in. Navigation preferences include the new pages; All Tools keeps them reachable at narrow sizes. Notes, calendar cache and transfer history are encrypted and included in data backup/import. Private subscription links and live download URLs are excluded from backups/history respectively.

0.39.1 · Intact button outlines

- Fixed cut-off rounded button outlines on hover and press. State feedback now stays within each button’s allocated bounds, including fixed AI navigation/toolbars; button sizes, spacing and click targets are unchanged.
- Added isolated native hover/press previews for all four AI tabs across 100%, 125%, 150% and 200% display scales.

0.39.0 · A calmer place to chat

- Conversation text uses a centered reading column up to 720 points wide, with 15-point body text, clearer paragraph/list spacing and full-height quote rules. Wide notches keep readable line lengths; narrow notches use all available width.
- User messages fit their contents. Repeated You/provider labels are removed; user bubbles and open assistant replies separate turns without extra chrome. Code and tables follow the chosen reading size.
- The pinned composer contains the model/effort controls and a clear send/stop action. Draft height follows measured text and stays bounded. Drafts remain editable during a response; model changes and sending still wait until the response ends.
- Conversation options include a saved 13–18 point text-size setting. A jump-to-latest action returns to the bottom and resumes following; scrolling up and selecting older text still keeps its position.
- PC chat refresh/import actions sit beside search. A quieter selected-chat marker and tighter rows leave more room in the sidebar. PC and saved reader actions align with the reading column.

0.38.0 · Current, clearer conversations

- Fixed stale local chats when provider logs exceed the read limit. The reader now loads the recent end of the file instead of its oldest section, with a bounded 200-message / 1 MiB reading window.
- Visible PC conversations check for changes about every two seconds. Appended records are read incrementally; unfinished records are retried, edited message IDs update once, and truncated/replaced logs reload safely. Tool events and reasoning remain excluded.
- Updates follow while reading at the bottom. Reading older text or copying a selection preserves the current snapshot and offers Show latest. A reader refresh control reloads the conversation; sidebar Refresh now reloads the selected chat too. Background completion does not switch the selected page.
- Progress/commentary updates fold into an Activity section with readable bullet entries. Completed replies stay separate, with native Markdown headings, bold text, lists, syntax-coloured code and highlighted links. Continuing in Notch carries the conversation without progress chatter.
- New Notch replies use consistent Markdown guidance across providers, while respecting the requested format. Browsing history never triggers model generation or rewrites original provider files.

0.37.0 · Clearer attachments and estimates

- Raw image attachment records now render as labelled local previews. Temporary, moved, unsupported or oversized pictures show a compact unavailable attachment instead of markup and paths. Literal examples inside code are preserved.
- Preview decoding runs on a bounded background worker with a small memory cache. It uses local user image references only, never downloads remote images and never sends attachment bytes to AI automatically. Clicking an available thumbnail opens the original image.
- Conversation copying keeps image labels while omitting internal markup and local image paths. User text surrounding attachments and conversation titles remain readable.
- Estimated token values now show one consistent dollar amount across totals, providers and projects. Provider estimates take precedence; otherwise known usage is valued at supported base rates. Ranges and trailing plus signs are removed. Coverage and pricing uncertainty remain separate from the number; reported API spend stays separate from token-value estimates.

0.36.0 · Chats that stay readable

- Fixed chat selection being cleared when scrolling hides an endpoint. Selection can span paragraphs, messages and code; dragging near the transcript edges scrolls it.
- Added Copy conversation to conversation options and Ctrl+Shift+C while pointing at the transcript. The complete currently loaded conversation is copied with speaker labels and Markdown/code intact. No persistent copy buttons were added.
- Internal question-reply envelopes now show readable questions and answers. Context-only records stay hidden; older exports with malformed nested IDs recover valid answers. Provider history files remain untouched.
- The AI navigation contains only centered Chat, Overview, Connection and Saved buttons on every page. The global provider menu and All AI label are removed. Provider tabs stay on the left inside Chat, alongside model/effort controls when space allows.
- Connection displays ChatGPT, Claude, OpenRouter and Local together, with independent status/actions and collapsible configuration. Editing a card preserves the Chat provider and draft. Overview and Saved keep their all-provider views.

0.35.0 · Clearer conversations

- AI chat fills the notch, with a pinned compact composer, no transcript container or message copy buttons, and no repeated helper footers. Model/effort controls adapt to the available width; the sidebar uses readable two-line conversation names.
- Replies render structured Markdown, selectable syntax-coloured code, tables, lists and highlighted links. Colouring stays off the UI thread; streamed unfinished code fences remain readable.
- Local conversations use provider titles or meaningful prompts instead of session identifiers. PC and saved readers share the same presentation.
- Overview combines connected AI providers, colour-coded quotas, activity and observed model tokens. Independent background account checks preserve the current chat and drafts. Provider details retain current-chat and specific-chat scopes.
- Usage calculations distinguish reported API spend, provider estimates and current list-rate token value. Resumed/forked histories are deduplicated; independent sessions remain separate. Cached reads/writes, speed and context tiers are accounted for when known. Missing categories show ranges, and incomplete or unpriced history stays visible.

0.34.0 · Room to read

- The AI conversation is integrated into the notch surface. The rounded inner chat container, message copy buttons, repeated sender labels, Conversations heading and persistent helper footers are removed. Text remains selectable for copying.
- The transcript fills the available pane instead of being capped inside nested scroll areas. The default 640-point window exposes 18–19 lines of chat text in the checked wide/narrow layouts; resizing reflows the reading area. No visible scrollbars are added.
- A compact composer stays at the bottom, grows for short drafts and scrolls inside a bounded area for long drafts. Enter sends, Shift+Enter adds a line. Reader position is preserved when incoming text arrives after scrolling up.
- Model and effort sit together on one toolbar. Custom model entry is inside the model picker; archive and saved-chat actions move into a small menu. Connection status details appear on hover or on the Connection page.
- The right-hand chat list has denser rows and a quiet divider instead of a separate card. Narrow notches show the chat list on demand without squeezing the transcript. PC and saved conversations share the same reading surface.
- Navigation, Overview cards and Connection spacing are more consistent. AI opens on Chat; account data, provider sign-in and existing conversations are preserved.

0.33.0 · A clearer timeline

- Home players have a larger, clearer seek control with immediate drag feedback, hover-time previews and keyboard seeking. A drag sends one final request on release instead of a request every frame. Rejected seeks restore the real position; changing tracks cancels an unfinished drag.
- Progress moves between provider updates using the timeline's timestamp. The elapsed and remaining labels follow scrubbing immediately, without growing the notch.
- Short tracks can show amplitude bars. For streaming apps, these are measured from that app's local audio session as it plays; unheard sections stay dim and unknown. This cannot predict future audio or show a full Spotify waveform before listening.
- Right-click the timeline and choose Load full waveform from audio file to reveal a local track's complete amplitude timeline, including silent intros. WAV, MP3, FLAC, M4A and Ogg are supported when their duration is reported. The file must match the current track's duration.
- Waveform work is limited to known tracks no longer than 8 minutes. Longer videos and unknown-duration streams keep the normal seek bar and skip analysis. Local analysis also checks the file duration before creating a decoder, caps file size at 256 MB, stops after 15 seconds and cancels when the track changes.
- Metering and file analysis stay off the UI and playback-control threads. Only amplitude bins are retained in memory; no audio recording, upload, download or waveform history is saved.

0.32.0 · Chats within reach

- A quieter chat workspace with a searchable chat sidebar on the right, separate Notch/This PC sources, a full-width conversation option, and draft-safe New chat.
- Claude now discovers the installed engine’s models and model-specific effort options. A custom model ID remains available for supported providers.
- Claude Overview includes local Code activity and known API-equivalent estimates, including cache reads and writes. Duplicate/replayed usage records are counted once. Plan-wide web/desktop/mobile quota remains on Claude’s own Usage page.
- Browse local Claude Code and Codex conversations, read their text, and continue a separate copy in Notch. Original provider history stays untouched.
- Import standard Claude or ChatGPT conversations JSON exports for regular web/desktop Chat history. Imports are encrypted locally, bounded and text-only; importing never sends a message or reconstructs missing billing/usage data.
- ChatGPT’s Connected label now describes sign-in clearly. Missing usage fields remain explained in Overview and coverage counts instead of a partial connection label.
- Settings > Island adds Snug, Standard and Roomy presets, height steps, adjustable title space and direct drag resizing.

0.31.1 · Small details, less space

- Home players show time remaining. Full player cards also show elapsed time; smaller spaces keep the remaining time beside the artist. Live streams with no reported duration do not show invented times.
- Click the green Keep awake icon on the compact notch to turn it off. Controls remain compact while hovered; repeated changes are blocked until Windows acknowledges the request.
- Playback hit areas now match the visible button spacing, so control clicks do not expand the notch.
- One click on a saved image or screenshot copies it. Dragging still drags the file out without copying; use Open to view the image.
- Copy confirmation uses spare header space and disappears after a moment. Narrow headers omit it. It no longer adds a footer row or increases the notch height.
- Compact width measures the visible content and gives song titles a shorter, truncated space. A short title no longer reserves a large empty area. Manually chosen width still acts as a minimum, and clock, battery and playback controls keep their space.

0.31.0 · Arrange, connect and keep

- A more useful AI workspace: model effort selection, encrypted local chat archives, and separate usage scopes for your Notch conversation, saved chats, account activity or a specific account chat.
- Richer ChatGPT overview with known API-equivalent cost estimates, cached-token discounts, model/project breakdowns, pricing coverage and readable billion/trillion token counts. Subscription billing is kept separate; unavailable costs stay unknown.
- Use reported reset credits inside Notch, with an explicit review step, a stable retry ID and refreshed limits. Sign-in completion refreshes the connection automatically.
- Cards and Stack now share the live placement editor used by Wide and Board. Each preset remembers its arrangement. Add AI, Files, Search and Battery blocks to Home.
- A dedicated playback command lane, immediate play/pause feedback and asynchronous native requests keep controls responsive while metadata/artwork load.
- The compact notch widens automatically to fit enabled playback controls, clock and battery.

0.30.0 · Connected AI

AI opens with a provider-aware Overview: live limit windows where supported, model usage from Notch, a daily activity grid and reset-credit availability when reported. ChatGPT uses its Codex engine; desktop Windows packages, per-user installs and current npm layouts are detected without relying on a terminal's PATH. Sign-in is checked, rather than inferred from the presence of an executable.

The selected connection is checked once when AI is opened or that provider is first selected. Later refreshes are manual. No model prompt, account sign-in or reset consumption happens automatically. A compatible engine can read account state, models, limits and daily usage through read-only RPC; older engines fall back to a local sign-in check and clearly labelled historical limit snapshots.

Each provider keeps its own model list, chat and usage. Switching providers clears transient key text and stale connection messages. Advanced connection settings include an executable picker. The chat model picker uses the connected provider's model list. Local chat requires a selected model and keeps the draft if one is missing.

0.29.0 · Room to arrange

Settings > Home adds Wide and Board presets alongside Cards and Stack. Drag a grip to swap blocks into spaces across the panel, including the music block. Each spatial preset remembers its arrangement; visibility switches remain separate from dragging. Neighbours move live, Escape restores the original arrangement, and saving waits until release. Expanded width can be dragged up to 1400 logical pixels, within the monitor.

The hide delay now starts at 0 seconds. Zero also closes the expanded notch on pointer leave; active typing, dragging and provider work still keep it open.
Image columns fit the available width. Filenames move into tooltips, Clear stays inside the panel, and automatic height follows the visible rows. Redundant page titles and audio status text are removed; unavailable volume controls still explain their state on hover. Scrollbars are hidden while scrolling remains available.
Search has left-aligned results, file locations, keyboard navigation and a compact automatic height. The timer drops its duplicated heading and its completion notice uses a smaller amber clock without a filled progress line.

0.28.1 · Focus handoff

The AI draft keeps its text when you switch apps, while releasing the notch so normal collapse and idle hiding work again. An in-progress reply can still keep the panel open. A native egui focus-loss regression test covers the handoff.

0.28.0 · Your island, your controls

Track-change popups are off, including for existing installations. Other popup types stay optional.
Choose click-to-expand in Settings > Behaviour. Hover still reveals a hidden compact notch.
Settings > Island controls the compact title, artwork, previous/play-pause/next, battery and clock. The expanded clock and battery can be hidden separately.
All Tools keeps every page reachable when quick-access tabs run out of room. Existing quick actions stay in the header.
AI brings Chat, Usage and Connections together. Choose Codex, Claude Code, OpenRouter, Ollama or a local OpenAI-compatible server.
Provider sign-in stays in its own app. OpenRouter keys use Windows encryption and are excluded from backups. Chat is in memory; no clipboard, screenshots or files are attached automatically.
Real provider token counts, reported plan windows and OpenRouter key/effective budgets. Missing or expired limits are labelled; none are estimated.
Manual release checks now point to JonathanWenell/Windows-Custom. Automatic downloads and installation remain disabled.

0.27.0 · Releases & local data

Settings now includes About: version, release notes, manual update checks and data tools.
Create a backup of your encrypted history, saved images and settings without stopping the notch.
Installed copies store personal data separately from the application. Portable copies keep NotchData beside the executable.
Import a NotchData folder or backup on restart. Existing data is backed up and kept for recovery.
Windows installer and clean portable package. Updates are manual; no background checks or automatic installs.

0.26.0 · Timer motion

Curved timer wheel, taller edge ticks, continuous trackpad movement and a softer settle.
Native-size digit rolls and live Home layout reordering.
