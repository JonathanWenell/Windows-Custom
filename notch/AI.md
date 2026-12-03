# AI in the notch

Open All Tools > AI. Overview, Chat and Connection share one panel. The selected provider is checked once when AI is opened or that provider is first selected; later refreshes are manual. Checks query account metadata or a loopback model list. They do not generate a reply, open sign-in or consume reset credits. Each provider has its own in-memory conversation. Switching providers does not send an existing conversation to the new provider. Messages are sent only when you press Send. There is no automatic model request, automatic clipboard attachment, screenshot upload or file attachment.

## Connections

**ChatGPT / Codex:** Notch can reuse the Codex engine bundled with the Windows desktop app. It checks registered OpenAI Windows packages, per-user installs, the terminal path and current npm native-engine layouts. Alternatively install the current [Codex CLI](https://developers.openai.com/codex/cli/). Click Sign in with ChatGPT in Connection to open the provider’s own login if needed. Refresh first to reuse an existing sign-in. Advanced connection settings include a native executable picker. Choose codex.exe, not ChatGPT.exe or another desktop launcher. The adapter uses `codex exec --json --ephemeral --ignore-user-config --ignore-rules --sandbox read-only`, disables shell/apply-patch/skills/apps/code-mode features and web search, and supplies no MCP servers. It uses an empty workspace under NotchData/AI. A version supporting these flags is required; unsupported versions fail instead of falling back to wider permissions. An optional .exe path and model override are available. The adapter does not read or copy auth tokens.

**Claude:** install [Claude Code](https://code.claude.com/docs/en/setup). Sign in opens `claude auth login`. Chat uses print mode with streamed JSON, no built-in tools, no MCP tools or servers, no user/project/local settings sources, and no session persistence. You can leave the model blank to use your provider default. Only the executable is needed; Notch does not bundle or install it.

**OpenRouter:** paste your own key in Connections and save it. Windows DPAPI encrypts it under Connections/openrouter.key.enc for your Windows profile. The key field is cleared after saving. Keys are not included in Notch backups, data imports or release packages. Use any model ID available to your key. Requests can consume your OpenRouter credits. This is separate from Claude/ChatGPT subscription access.

**Local:** start Ollama or an OpenAI-compatible local server such as LM Studio. Set its loopback URL and protocol, then connect to load installed models. Ollama normally uses http://127.0.0.1:11434 and LM Studio normally uses http://127.0.0.1:1234. Local requests explicitly bypass environment proxies and reject non-loopback hosts, credentials, query strings and redirects. A local server can itself use remote models; its configuration remains your responsibility.

## Usage

- Input, output and cached token counts come from provider responses for this chat. Cost/API value appears only if reported, and is not your subscription bill.
- ChatGPT/Codex uses a short-lived, owned app-server process and only the documented read-only methods account/read, account/rateLimits/read, account/usage/read and model/list. It does not create threads or turns, retrieve credentials, redeem reset credits or send messages. Identity reads request refreshToken=false. Email is discarded; only plan/connection state and usage fields are retained in memory. Engine detection and actual sign-in are separate from model-request access.
- Older or incompatible engines fall back to a bounded local login-status check and the most recent bounded Codex limit snapshot. Fallback data is labelled historical. Notch does not read or copy auth files. The engine itself manages its own authentication and may refresh its own credentials while answering provider requests.
- The activity grid uses provider daily token buckets when available. Otherwise it shows tokens reported for requests made in this Notch run. Missing days remain unknown, distinct from reported zero. Model breakdowns count Notch requests grouped by the selected model; Provider default/auto is not relabelled as a guessed underlying model. No prices or subscription spending are estimated.
- Reset credits are shown only when the provider supplies an available count. Manage in ChatGPT opens the provider; Notch does not consume resets. Account-wide projects/spending are not invented when the connection does not expose them.
- Claude plan windows appear only if the CLI reports a supported rate-limit event. If it does not, the panel says the limits are unavailable; chat token usage can still be shown.
- OpenRouter Refresh reads the authenticated key endpoint. An effective budget takes precedence over a simple key limit. A missing key limit does not mean unlimited account credits.
- Local models have no subscription quota supplied by Notch. Their server's token counts are shown after a reply.
- Expired snapshots are labelled rather than reset to a made-up percentage. After the initial check on opening AI, Refresh is manual.

Stop keeps a partial reply. CLI cancellation kills the owned provider process group; closing Notch also terminates that group. HTTP cancellation closes the stream when a read returns; a stalled request may take until its timeout to stop. Replies are bounded to 256 KB, outgoing context to 64 KB/40 messages, and HTTP outputs to 4,096 tokens. These transport bounds are not a spending guarantee.

Conversations are not saved to disk by Notch. New chat clears the current conversation and its chat counters while preserving observed account data, models and aggregate Notch usage for this run. Switching providers clears transient key input and stale connection notes; data stays with the provider that supplied it. Provider CLIs/servers may keep their own operational logs according to their settings. Reconnecting and signing out of a provider remain under its own account tools.

## Protocol references

[Claude CLI](https://code.claude.com/docs/en/cli-reference), [Codex configuration](https://developers.openai.com/codex/config-reference/), [OpenRouter limits](https://openrouter.ai/docs/api/reference/limits), [Ollama chat](https://docs.ollama.com/api/chat).

[Read-only Codex account interface](https://learn.chatgpt.com/docs/app-server), [CLI sign-in status](https://learn.chatgpt.com/docs/developer-commands).
