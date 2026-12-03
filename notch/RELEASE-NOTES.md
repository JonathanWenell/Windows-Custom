Windows Custom · Notch 0.33.0 for Windows 10/11 x64.

- Home players have a larger, clearer seek control with immediate drag feedback, hover-time previews and keyboard seeking. A drag sends one final request on release instead of a request every frame. Rejected seeks restore the real position; changing tracks cancels an unfinished drag.
- Progress moves between provider updates using the timeline's timestamp. The elapsed and remaining labels follow scrubbing immediately, without growing the notch.
- Short tracks can show amplitude bars. For streaming apps, these are measured from that app's local audio session as it plays; unheard sections stay dim and unknown. This cannot predict future audio or show a full Spotify waveform before listening.
- Right-click the timeline and choose Load full waveform from audio file to reveal a local track's complete amplitude timeline, including silent intros. WAV, MP3, FLAC, M4A and Ogg are supported when their duration is reported. The file must match the current track's duration.
- Waveform work is limited to known tracks no longer than 8 minutes. Longer videos and unknown-duration streams keep the normal seek bar and skip analysis. Local analysis also checks the file duration before creating a decoder, caps file size at 256 MB, stops after 15 seconds and cancels when the track changes.
- Metering and file analysis stay off the UI and playback-control threads. Only amplitude bins are retained in memory; no audio recording, upload, download or waveform history is saved.

Use Setup.exe, or extract Portable.zip and open the top-level Notch.exe. Quit an older running copy from the tray before switching copies. Local data is preserved. This remains an early unsigned release with manual updates.

Validation: 176 passing tests, 16 native scenes/checks including pointer scrubbing and 12 resize gestures. Audio decoding uses synthetic PCM fixtures, including a 30-second silent intro. No real playback, volume, clipboard, power, sign-in or paid AI actions were performed; installer execution and a normal desktop launch were not tested.
