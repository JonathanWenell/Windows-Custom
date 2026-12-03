# AI in the notch

Open All Tools > AI. Chat, Usage and Connections share one panel. Each provider has its own in-memory conversation. Switching providers does not send an existing conversation to the new provider. Messages are sent only when you press Send. There is no background model request, automatic clipboard attachment, screenshot upload or file attachment.

## Connections

**Codex:** install the current [Codex CLI](https://developers.openai.com/codex/cli/). Click Sign in in Connections to open the provider's own login. The adapter uses `codex exec --json --ephemeral --ignore-user-config --ignore-rules --sandbox read-only`, disables shell/apply-patch/skills/apps/code-mode features and web search, and supplies no MCP servers. It uses an empty workspace under NotchData/AI. A version supporting these flags is required; unsupported versions fail instead of falling back to wider permissions. An optional .exe path and model override are available. The adapter does not read or copy auth tokens.

**Claude:** install [Claude Code](https://code.claude.com/docs/en/setup). Sign in opens `claude auth login`. Chat uses print mode with streamed JSON, no built-in tools, no MCP tools or servers, no user/project/local settings sources, and no session persistence. You can leave the model blank to use your provider default. Only the executable is needed; Notch does not bundle or install it.

**OpenRouter:** paste your own key in Connections and save it. Windows DPAPI encrypts it under Connections/openrouter.key.enc for your Windows profile. The key field is cleared after saving. Keys are not included in Notch backups, data imports or release packages. Use any model ID available to your key. Requests can consume your OpenRouter credits. This is separate from Claude/ChatGPT subscription access.

**Local:** start Ollama or an OpenAI-compatible local server such as LM Studio. Set its loopback URL and protocol, then connect to load installed models. Ollama normally uses http://127.0.0.1:11434 and LM Studio normally uses http://127.0.0.1:1234. Local requests explicitly bypass environment proxies and reject non-loopback hosts, credentials, query strings and redirects. A local server can itself use remote models; its configuration remains your responsibility.

## Usage

- Input, output and cached token counts come from provider responses for this chat. Cost/API value appears only if reported, and is not your subscription bill.
- Codex Refresh scans a bounded portion of local Codex activity for the last reported rate-limit snapshot. Only usage fields are extracted; prompts and replies from those sessions are not shown, stored or sent elsewhere. The observation time and source are displayed. These are historical snapshots, not a live account poll. Activity with a different Codex model/limit bucket may report different windows.
- Claude plan windows appear only if the CLI reports a supported rate-limit event. If it does not, the panel says the limits are unavailable; chat token usage can still be shown.
- OpenRouter Refresh reads the authenticated key endpoint. An effective budget takes precedence over a simple key limit. A missing key limit does not mean unlimited account credits.
- Local models have no subscription quota supplied by Notch. Their server's token counts are shown after a reply.
- Expired snapshots are labelled rather than reset to a made-up percentage. Refresh is manual.

Stop keeps a partial reply. CLI cancellation kills the owned provider process group; closing Notch also terminates that group. HTTP cancellation closes the stream when a read returns; a stalled request may take until its timeout to stop. Replies are bounded to 256 KB, outgoing context to 64 KB/40 messages, and HTTP outputs to 4,096 tokens. These transport bounds are not a spending guarantee.

Conversations are not saved to disk by Notch. New chat clears the current conversation and its counters while keeping the observed account snapshot. Provider CLIs/servers may keep their own operational logs according to their settings. Reconnecting and signing out of a provider remain under its own account tools.

## Protocol references

[Claude CLI](https://code.claude.com/docs/en/cli-reference), [Codex configuration](https://developers.openai.com/codex/config-reference/), [OpenRouter limits](https://openrouter.ai/docs/api/reference/limits), [Ollama chat](https://docs.ollama.com/api/chat).
