WINDOWS CUSTOM · NOTCH 0.42.0 — Rust desktop companion for Windows

RUN
Double-click Run.cmd. It opens the current build, refreshes the stable Notch.exe
copy and closes older Notch builds from this same application folder first.
Keep the application folder together. NotchData is preserved during updates.
Windows 10/11 x64 and a working OpenGL graphics driver are required.
You can also use the per-user Windows installer and its Start menu shortcut.
No .NET runtime, browser, web server or account is required to run Notch.

WHAT'S NEW
0.42 refines Notes, Calendar, Transfers and AI comparison. Notes has preview
rows and a single writing/checklist scroll area, with list/back navigation in
a small notch. Calendar features the next meeting once, with a date badge and
clear Join action. Transfers groups active/recent files with compact actions
and All/Active/Finished filters. AI comparison uses paired model selectors.

0.41 adds note search (Ctrl+F), new-note focus (Ctrl+N), and opens the note shown
on Home. Chat find supports Ctrl+G / Ctrl+Shift+G; Escape dismisses find/edit
before collapsing the island. Transfers show measured speed/ETA and use server
filenames. Successful copies stay accessible if removing a move source fails.
Calendar has clearer day/time labels and retains its countdown in shallow Home
slots. Progress respects reduced motion; empty files show complete correctly.

0.40 adds conversation find (Ctrl+F), edit/resend, retry and model comparisons.
Right-click a message for actions. Earlier versions save before branching.
Quick Notes provides encrypted autosave, checklists, pins and trash recovery.
Calendar imports .ics files or subscribes to HTTPS/webcal feeds, with a meeting
countdown and Join button. Transfers handles downloads and file copies started
in Notch, with real compact progress and Open/Folder/Move/Add to shelf actions.
Add the optional Notes, Calendar and Transfers blocks in Settings > Home.

0.39.1 fixes button hover/press outlines being clipped at toolbar boundaries.
Button sizes and spacing are preserved.

0.39 gives AI chat a centered reading column, larger adjustable type and cleaner
message spacing. User bubbles fit their contents; replies use the open surface.
Model/effort controls sit in the pinned composer. You can draft during a reply,
and jump back to the latest message after scrolling up. PC chat refresh/import
actions share the search row. Change text size in the conversation options menu.

0.38 fixes stale PC chats when their logs exceed the read limit. The reader opens
recent messages, follows appended records while visible, and keeps new content
ready behind Show latest when you are reading older text or copying a selection.
Refresh also reloads the open conversation. Progress updates fold into Activity;
completed replies keep their headings, bold text, bullets, code and links.

0.37 replaces raw image records with local attachment previews and a compact
unavailable state for missing pictures. Literal code stays intact. Conversation
copying keeps attachment labels and omits their local paths. Usage estimates now
show a single amount; coverage and uncertain pricing details stay separate.

0.36 keeps chat selections while scrolling, adds edge-drag selection scrolling,
and offers Copy conversation in the options menu (Ctrl+Shift+C over the chat).
Internal question-reply records become readable answers. Connection shows all
four providers together. The main AI tabs are centered across every page; Chat
provider tabs sit on the left without a global provider dropdown.

0.35 adds structured AI replies: headings, lists, links, tables and coloured code.
The chat fills the notch with a pinned composer and a quieter two-line chat list.
Overview brings connected providers together with distinct colours. Usage values
separate provider-reported spend from estimates, with ranges and coverage where
metadata is incomplete. Native conversation titles replace session identifiers.

0.34 integrates AI conversations into the notch with a full-height transcript,
compact pinned composer, denser sidebar and quieter controls. Copy message text
by selecting it; copy buttons and repeated helper labels are removed. PC and saved
chats share the same reading layout. Narrow notches open the chat list on demand.

0.33 adds instant seek previews and amplitude timelines for tracks up to 8 minutes.
Streaming waveforms build as the local app plays. Right-click the timeline to load
a matching local audio file for the full waveform, including silent intros. Longer
tracks skip waveform work. Analysis stays local, off the UI and playback threads.

Audio decoding uses the unmodified Symphonia 0.5.5 libraries (MPL-2.0).
Their source and notices are available at:
https://github.com/pdeljanov/Symphonia/tree/v0.5.5
License: https://www.mozilla.org/MPL/2.0/

0.32 adds a right-hand chat sidebar, PC conversation browsing, Claude model/effort
discovery and local Code usage estimates. Import conversation JSON exports for
regular Claude/ChatGPT web or desktop chats. Settings > Island adds size presets,
height steps and title-space control. See AI.md for source and export limits.

0.32.0 shows track time remaining, enables the compact Keep awake toggle and copies
images with one click. Copy feedback uses spare header space without adding height.
The small notch measures short titles and truncates long ones to keep it compact.

0.31 adds effort selection, encrypted local chat archives, scoped usage, known
API-equivalent estimates with coverage, and explicit in-app reset-credit use.
Cards and Stack gain live placement, with optional AI/Files/Search/Battery blocks.
Playback runs on its own control lane. The small notch widens to fit enabled items.

0.30 adds the connected AI Overview: limits, model usage, an activity grid and
reported reset credits. ChatGPT's bundled Codex engine can be detected from Windows
app packages without a terminal PATH. Existing sign-in is checked and reused.
AI checks the selected connection once on opening; later refreshes are manual.
Each provider keeps its own models and conversation. No prompt, sign-in or reset
is started automatically. See AI.md for setup and data sources.

0.29 adds Wide and Board presets in Settings > Home. Drag grips to move blocks
across preset spaces; each preset keeps its own positions. Visibility controls
stay separate. Escape cancels a drag. Drag the notch edges to resize it, up to
1400 logical pixels within your monitor. Behaviour > Hide after can be 0 s.
The image gallery fits its controls, search is more compact, repeated page labels
are removed, and scrollbars are hidden without disabling scrolling.

0.28.1 fixes AI focus handoff: switching to another app keeps the draft but lets
the notch collapse and hide normally. Replies in progress can still keep it open.

0.28 turns track-change popups off, including for existing copies. Other notices
remain optional. Settings > Behaviour adds Click to expand; hover still reveals
a hidden compact notch. Settings > Island lets you choose the title, artwork,
previous/play-pause/next, battery and clock. The expanded clock and battery are
separate options. All Tools keeps every page reachable when quick access fills up.

AI combines Chat, Usage and Connections. Choose Codex, Claude Code, OpenRouter,
Ollama or a local OpenAI-compatible server. Use your own provider sign-in, key or
local model. See AI.md for setup. Limits are reported only when real data exists;
unknown and expired snapshots are labelled. Keys are encrypted with Windows DPAPI
and excluded from backups/imports. Chats stay in memory unless explicitly archived with Windows encryption. No clipboard,
screenshots or files are automatically attached. Cloud AI receives messages you send.

Manual release checks now use JonathanWenell/Windows-Custom on GitHub. Downloads
and automatic update installation remain disabled. The release includes a Windows
installer and a clean portable ZIP. This is an early, unsigned build.

0.27 starts the release and update foundation. Settings > About shows the version,
release notes, manual release checks and data tools. Check release folder reads
releases.stable.json from a local release output. There is no configured online
feed, background checking, package download or automatic installation in this build.

Back up now copies your encrypted history, settings and saved images into a sibling
NotchBackups folder. File-shelf originals remain untouched. Import data validates a
NotchData folder or backup, then offers to restart and import. Current data is backed
up first and its old directory is also retained. History requires the same Windows
user and DPAPI profile. Use completed backups for recovery; incomplete staging
folders are not completed backups.

The installer stores your data in %LOCALAPPDATA%/Notch/UserData, outside the app's
installation. Portable copies continue using NotchData next to the executable.
To move from portable to installed, close the portable copy, open the installed copy,
then choose Settings > About > Import data and select the old NotchData folder.
Keep the source folder. The installer and personal binaries are currently unsigned.

0.26 gives the timer ruler a rounded wheel profile. Ticks follow a shallow circular
projection: spacing compresses, bars become taller/thinner, and labels recede toward
the sides. The center stays stable under the selection pointer. Text remains native
size; only tick geometry changes. There are no blurred or stretched text layers.

Clicking and dragging use the inverse of the same curve, so a tick remains aligned
with the point you grabbed across the face. The mapping continues smoothly beyond
the visible edges. At the minimum/maximum duration, the wheel gives slightly under
the pointer, then settles back on release. This visual resistance never changes the
valid duration limits. Reduced motion keeps the curved shape and snaps the settle.
Fine trackpad deltas move the wheel continuously and accumulate into minute steps;
a mouse-wheel notch changes one minute. Custom seconds are retained, and the wheel
settles onto the selected tick when scrolling stops. The existing fractional ticking,
fixed-width digit rolls and live Home reordering remain.

0.25 refines ticking, rearrangement and control feedback.
The timer ruler uses the full remaining duration for continuous movement. Changed
digits roll through fixed-width, clipped slots over 180 ms; punctuation stays still.
The Home timer and expanded clocks share the same treatment. Stopwatch hundredths
update without a rolling effect. Active visible time views request updates about
60 times per second; hidden/idle views keep their normal low-frequency polling.
Motion changes presentation only: countdown completion still uses its Instant deadline.

Settings > Home now rearranges blocks while you hold the grip. The held card follows
the grab point; neighbours slide to their new slots. There is no insertion line.
Release commits the previewed order. Escape restores the order from before the drag.
Dragging near the visible list edges scrolls it. Settings writes wait until release.
Switches and arrows remain separate controls and never start dragging.

Hover/press feedback and keyboard-focus outlines are more consistent across timer,
reorder, utility, media and volume controls. Disabled custom buttons no longer take
click focus. Reduce motion removes digit rolls and neighbour slides while preserving
direct pointer tracking. Returning to a view does not replay stale ticking transitions.

0.24 fixes Home layout controls and replaces the timer with the supplied ruler design.
Layout editing is in Settings > Home. The Home page has no Edit layout toolbar.
Only the six-dot grip starts a drag. Visibility switches and up/down arrows are
independent click controls. Two columns and Full width layouts remain available.
The header clock and Home clock block now have independent visibility controls.

Timer uses a horizontal minute ruler, amber readout, underline tabs and a small
Start/Pause control. Drag left/right, click a tick, scroll or use arrow keys to
change minutes. The centered triangle marks the selected time. Click the readout
or use the three-dot menu to enter precise hours/minutes/seconds. Reset returns
to the chosen duration; Again restarts it. Timer starts at 15 minutes by default.
Pomodoro provides 25-minute Focus and 5-minute Break phases; after completion the
primary button starts the other phase. It doesn't automatically start a new phase.
Stopwatch has Start, Pause and Reset. Changing modes leaves running clocks intact.
All clocks are temporary and do not survive app exit.

The app uses neutral dark surfaces, smaller corner radii and restrained control
colors. Timer feedback uses amber; active Keep awake and copy confirmation use green.
The previous large dial, wheel-picker panels and motivational timer captions are gone.
Home still supports Clock, Latest capture, Clipboard and Timer blocks; change their
visibility/order in Settings > Home. Existing local history and layout choices remain.

0.22 makes text sharper and easier to read. Resizing reflows the layout at native
Windows DPI instead of stretching rasterized text. Small labels are at least 12 points,
secondary text is brighter, and stationary surfaces are opaque. Shell edges/reveal
motion align to physical pixels. Opening/hiding moves text without scaling it;
compact and expanded text no longer overlap. Tabs appear immediately at full opacity.
Narrow layouts, the timer, settings sections and inline volume adapt to available space.

The moon now means Lock & screen off. It locks Windows, confirms the locked session,
and requests display-off while keeping the computer running and apps open. It doesn't
sign out. Move the mouse or press a key to wake the display, then unlock as usual.
A temporary system-only hold prevents idle sleep while this dark session is active.
It releases after unlock, restoring your prior Keep awake choice. If Notch exits,
Windows releases the hold. Manual sleep, lid/critical-battery and system policy apply.
Failed lock confirmation leaves the screen on. Errors stay visible until dismissed.
No shutdown, suspend or hibernation API is used by this action. The latest result is
recorded in NotchData/screen-off-last-result.json without clipboard contents.

Keep awake remains available via the coffee-cup icon or Home > Quick actions.
Green means Windows accepted the PC-and-display hold. Click again to release it.
It starts off, isn't saved, and releases when Notch exits. Hiding doesn't disable it.
No power-plan edits, administrator rights or simulated input are used.

Previous volume fix:
0.19 fixes volume control. For Spotify desktop, the notch uses Spotify's own local
volume slider through Windows accessibility, instead of its independent mixer level.
It reads the real value, confirms writes and refreshes changes made inside Spotify.
Inactive audio sessions cannot enable the slider. Playback must render audio on this PC;
phone/other-device playback, disabled/read-only controls and missing providers disable it.
Disabled sliders have no thumb, accept no mouse/arrow input and explain their state.
Rapid drag requests coalesce; delayed responses cannot overwrite a newer requested value.
The caption distinguishes Spotify volume from Windows app-mixer volume for other apps.
No Spotify login, Web API, network access, synthetic key presses or focus changes are added.

Features introduced in 0.18:
1. Activity popups: new tracks, app volume, charging changes and completed timers.
   Initial media/battery snapshots stay quiet. Bursts coalesce; timers take priority.
   Popups expire and open the relevant controls when clicked. Each type can be disabled.
   They respect reduced motion, fullscreen apps, expanded controls, resizing and capture.
2. Customizable Home: show, hide and reorder Now playing, Clock & date, Latest capture
   and Quick actions. Drag the grip or use the up/down arrows in Home settings.
   Navigation tabs can be hidden individually. Home and Settings stay accessible.
3. Pins for text, saved pictures and shelf references: up to 20 in each collection.
   Pins stay first and survive normal limits, expiry and Clear. Clear includes pins
   only when its explicit confirmation checkbox is selected.
4. Display picker and optional Follow cursor. Moving between screens waits briefly
   and pauses during input or resizing. A disconnected screen falls back to another.
   Capture saves the display currently hosting the notch.
5. Default-microphone mute/unmute and Lock PC join Screen off in Quick actions.
6. Privacy: app capture exclusions and optional expiry of unpinned text/copied images.
   Both start off/empty. Pins and original shelf files survive cleanup.
7. Record/clear/reset shortcuts for reveal, search, clipboard, timer and screenshot.
   Windows must accept changes before they are saved; conflicts restore previous keys.
   Ctrl + Alt + N remains a fixed recovery shortcut.
8. Optional Start this copy when I sign in. This update does not enable startup.

NOTCH, HIDING & MOTION
Starts as a compact notch attached to the top edge of the selected display.
Hover briefly or click to expand. Moving away returns it to the compact view.
Typing, dragging and interacting keep the controls open. Escape or the up-chevron
collapses it immediately; leave and return to expand again.
Layout > Floating style switches both views to a floating island.
Spring transitions reverse smoothly. Reduce motion removes the transitions.
Idle hide is on by default, after 8 seconds. Reveal at the notch's top-centre position
on its selected display. Its default reveal zone is 272 x 58 logical pixels and stays
at least as large as the compact notch.
Ctrl + Alt + N reveals the notch and exits resizing/shortcut recording. Clicking the
tray icon or opening the app again also restores it. If another app owns a shortcut,
an error is shown; the tray still works. Quit is an explicit system-tray command.
There is no close/hide button in the panel. Hiding does not pause clipboard capture.

SETTINGS & RESIZING
Layout: display, Follow cursor, attached/floating style and both view sizes.
Home: widget order/visibility and navigation-tab visibility; Reset restores defaults.
Clock: time on the compact notch and expanded header, 12/24-hour time, seconds, date
and compact battery percentage. Time follows the Windows local clock.
Behaviour: idle hide/delay, reveal-zone size, fullscreen hiding, motion and popups.
History: capture switches, recent-image limit, app exclusions and optional expiry.
System: Windows startup and keyboard shortcuts.
Each section scrolls independently when the chosen panel height is small.
Drag either side, the bottom edge or a lower corner of an expanded panel. It stays
centred. Width-only dragging preserves automatic height. Dragging the bottom selects
manual height, starting from the height you can see.
Layout > Compact notch > Resize holds the compact view open while you size it.
Layout > Expanded panel > Resize offers the same persistent sizing mode for the panel.
Done returns to Settings. Escape cancels a held drag or finishes sizing mode.
Automatic panel height and Reset sizes are available in Layout.
Changes follow the cursor immediately and save after release. Width reflows controls;
short panels scroll. The native window/OpenGL surface and pointer origin stay fixed.

MEDIA & QUICK ACTIONS
Uses the playing app's Windows media session for artwork, play/pause, skip and seek.
For Spotify desktop, inline volume follows Spotify's own exposed, writable volume slider.
The Spotify window must expose that control through Windows accessibility. If it is
closed to the tray, unavailable, ambiguous, disabled or read-only, Notch disables volume.
There is no Spotify fallback to Windows' independent mixer level. Spotify Connect phone
volume is not controlled; use the playing device's volume controls.
For other apps, the slider controls active matching Windows app audio sessions. This
level can differ from an app's internal slider. Browser tabs share program-level volume.
Neither route changes system/master volume or a different app. Capability is rechecked
before writes, with source-app validation and confirmed readback; failures show inline.
Unavailable controls are disabled. Windows does not expose synced lyrics.
Battery percentage/charging status come from Windows; desktops without a battery show AC.
Mic controls Windows' current default input device, not a particular conferencing app.
Lock locks Windows. Screen off also turns off the display and keeps apps running.
Both require an explicit click. Repeated requests are guarded; failures show a message.
These actions and microphone changes never run during startup, previews or tests.

CLIPBOARD, PICTURES & FILES
Future copied text/images are captured by default. Existing contents at launch are
ignored. Pause either type independently in History or use the Clipboard Capture box.
Clipboard holds 40 recent text items plus up to 20 pins. Click a row to copy; a green
check acknowledges success. Filter searches the full text. Hover for a bounded full
preview. Pin and remove controls are separate from Copy.
Images saves copied pictures, screenshots and completed Windows snips. Capture hides
Notch first and saves the selected display once. Snip opens Windows' region selector;
copy/finish the snip to save it. Win + Shift + S also works while capture is enabled.
Import accepts PNG, JPEG, BMP and WebP pictures. Managed images are stored as PNG.
Select an image and Copy to paste pixels into an image-capable app. Copy publishes
PNG and Windows DIBV5 formats, preserving transparency. Drag-out transfers a file.
The latest 24 unpinned images are kept by default; change this from 5 to 100. Pins
are extra. Clear deletes managed copies, not original files elsewhere.
File shelf: drop files/folders in or use Add files. Copy/paste, drag out or double-click
to open. Removal/Clear/expiry never delete original shelf files. Pinning keeps an item
until explicitly removed or cleared with Include pinned selected.
The timer has a draggable minute ruler, precise durations, pause/resume and reset.
Remaining time appears in the compact notch. Timers do not survive exit.
Search defaults to Ctrl + Alt + Space; arrows and Enter open results. Search covers
Start Menu shortcuts and bounded filename scans of Desktop/Documents/Downloads
(five levels, 8,000 entries per root), skipping cloud placeholders and junctions.

PRIVACY & STORAGE
Product data stays in NotchData beside portable copies, or in
%LOCALAPPDATA%/Notch/UserData for installed copies:
  settings.json — preferences, without clipboard contents
  history.enc   — text, image metadata and shelf paths; encrypted with Windows DPAPI
  Images\      — ordinary, unencrypted PNG copies for local opening/dragging/sharing
DPAPI is tied to your Windows account and does not protect against apps running as you.
Moving history to another Windows account may make it unreadable. Unreadable history
is preserved and is not overwritten. Original files are never deleted.
Windows clipboard exclusion markers supplied by password managers are respected.
History > Excluded apps accepts executable names, such as keepassxc.exe, manually or
from an .exe picker. Rules check clipboard-owner and foreground processes before and
after opening the clipboard. If rules exist and either process is unknown, the copy
is skipped. Excluded copies are not replayed after focus changes. These rules identify
apps; they do not classify secrets or recognize every sensitive copy.
Expiry is Off, 1 hour, 1 day, 7 days or 30 days. It removes older unpinned text and
managed images, preserving pins and file-shelf references. Cleanup runs at startup,
after changing the setting and roughly once a minute while Notch runs. Nothing runs
after Quit. Metadata is saved before expired PNGs are deleted; save errors retain data.
Text is limited to 64 KiB per item. Import/capture is limited to 32 MiB with image
dimension/allocation limits. Large/unsupported images are skipped.
No continuous screen capture, cloud backend, analytics or AI. Update checks are
manual. The personal build has no online feed configured and never downloads or
installs update packages. No history or saved images are sent to a release server.
Media artwork comes from the source app's media session. That app can use its own network.

SHORTCUTS & STARTUP
In System, click an assignment and press Ctrl and/or Alt, optionally Shift, with a
letter, number, Space or F1–F11. Escape cancels. Windows key combinations and F12
are unsupported. Release keys to apply. Conflicts report an error and restore prior keys.
Clearing Reveal notch does not remove Ctrl + Alt + N. The tray remains a fallback.
Shortcuts stay active only while this app runs.
Startup is read from Windows; preferences or updates never silently enable it.
The toggle changes only HKCU\Software\Microsoft\Windows\CurrentVersion\Run\NotchRustLocal.
Its quoted command points to the stable Notch.exe in this folder. Run.cmd refreshes it.
A stale/missing alias reports an error and asks you to open Run.cmd once.
An entry for another Notch folder is identified before replacement. Turning off this
copy never deletes another folder's entry. No administrator privileges are required.
Windows Startup Apps, organizational policy or sign-in scheduling can block/delay launch.
Turn startup off before moving/deleting the folder, then enable it from its new location.

BUILD & CHECKS
This personal build is unsigned. Source: Cargo.toml, Cargo.lock, src. Build with
Build-Rust.ps1 or Build.ps1 using Rust MSVC and Visual C++ / Windows SDK tools.
Build-Rust.ps1 -Test runs tests without changing clipboard, microphone, power or startup.
Build-Rust.ps1 -DebugBuild creates a development executable. Release links the C runtime
statically. Cargo downloads dependencies at build time; product features stay local.
--preview-dir PATH exports app-owned demo frames. It has no capture/media workers,
tray, global shortcuts or startup writes. Fixtures use the real native UI renderer.
It does not capture the desktop or move your cursor.
--preview-dpi FLOAT simulates a pixel density for native rendering checks.
--preview-config PATH supplies demo settings. --preview-stills-only exports seven views.
Without --preview-stills-only or --preview-view it also exports motion.gif and frames.
--preview-view accepts media, media-capture, media-mic-muted, compact-artwork/clock,
media-spotify, media-spotify-remote/disabled/unavailable/failed and media-mixer,
media-sleep-pending/error/accepted and compact-sleep-error,
media-awake, media-awake-pending/error and compact-awake,
timer-ready/running/paused/complete/hours/custom/pomodoro/stopwatch, home-custom/editor/copy/empty, clipboard, clipboard-filtered/copied/confirm/empty,
clipboard-pinned/pinned-confirm, images-pinned, shelf-pinned, popup-track/volume/charging/timer,
settings, settings-home/clock/behaviour/history/privacy/system/shortcuts-recording/startup-error,
settings-resize and resize-compact. home-polish-test and timer-polish-test exercise
live rearrangement and a 72-frame native timer motion capture without desktop input. Use complete names (for example timer-paused).
--preview-collapsed can be combined with a timer fixture.
--preview-view resize-test injects synthetic input into the app's native renderer and
writes resize-test.json, checking capture/release/cancel, viewport stability and saves.
--monitor-self-test PATH enumerates connected displays without moving/capturing anything.
--controls-self-test PATH reads default microphone state without recording/changing mute.
--startup-self-test PATH reads this app's startup entry without changing it.
--screen-off-self-test PATH only reads the current session's lock state. It never locks,
blanks, suspends or logs off the PC. --sleep-self-test is a compatibility alias.
--keep-awake-self-test PATH briefly enables/releases a hold on its own diagnostic
thread and verifies drop cleanup. It exits with no hold active. It never requests sleep,
edits a power plan, simulates input or changes another thread's execution state.
--audio-self-test PATH creates an inactive, nonpersistent Notch-owned test session and
verifies that inactive volume/mute writes are blocked. No stream starts.
--volume-self-test PATH tests the production native range code using a hidden trackbar
owned by Notch. It checks read/write confirmation and rejects disabled controls. It
does not touch Spotify, real audio levels, the clipboard, cursor or keyboard focus.
See verification.txt in the packaged folder for results and practical test limits.


pulldown-cmark-0.13.6
The MIT License

Copyright 2015 Google Inc. All rights reserved.

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in
all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN
THE SOFTWARE.


syntect-5.3.0
MIT License

Copyright (c) 2017 Tristan Hume, Keith Hall, Google Inc and other contributors

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
