# c-usage-widget

A Windows tray widget that shows your Claude Code plan usage: 5-hour and weekly limits, tokens, and cost.

English | [日本語](README.ja.md)

Unofficial community tool. Not affiliated with Anthropic.

<table><tr>
<td valign="top"><img src="images/screenshot-system.png" alt="System theme, English UI, all sections (sample data)" width="270"></td>
<td valign="top"><img src="images/screenshot-neon.png" alt="Neon theme, English UI, limits near the cap, calendar, conversations and main and sub-agent model breakdown (sample data)" width="270"></td>
<td valign="top"><img src="images/screenshot-terracotta.png" alt="Terracotta theme, Japanese UI, limits and the daily token trend only (sample data)" width="270"></td>
</tr></table>

## Features

- 5-hour and weekly limits with reset times and a pace forecast; usage in the tray icon and threshold notifications
- Token activity by day, week or month, with a calendar and an hour-of-week heatmap
- Breakdown by model, main agent vs. subagents, conversation and project
- Cache hit rate and savings; monthly API-equivalent cost against your plan fee (USD or JPY)
- Reads logs from Windows and running WSL distributions; five color themes (System by default)
- Statistics export (JSON, Markdown) to review your Claude Code setup (beta)
- English and Japanese UI (switch in Settings)

## Install

1. Download `c-usage-widget.exe` from [Releases](../../releases), put it in a permanent folder and run it.
2. Verify it with `gh attestation verify .\c-usage-widget.exe --repo 7chjp/c-usage-widget` or against `SHA256SUMS.txt`.
3. The exe is unsigned, so SmartScreen shows a warning: choose "More info", then "Run anyway".

Requirements:

- Windows 10/11 with WebView2
- Claude Code signed in with a Pro or Max plan. Without it the limits are hidden, but log statistics still work

Click the tray icon to open the panel. Drag the header to move it and the side edges to resize; both are remembered. The pin keeps it open (on by default); the gear opens Settings. Claude Code deletes logs after 30 days by default; add `"cleanupPeriodDays": 365,` to `~/.claude/settings.json` to keep more.

## Rate limit data

| Source | How it works |
| ------ | ------------ |
| Login token (default on) | Calls Anthropic's undocumented usage endpoint with Claude Code's local OAuth token every 5 minutes. The token is never stored, refreshed or sent elsewhere. Depending on how Anthropic's terms are interpreted this may not be permitted, so it can be turned off in Settings or the tray menu. |
| statusLine (no token) | Add the snippet below to Claude Code's `settings.json`. `--statusline` reads Claude Code's JSON from stdin and saves the values locally; it never touches the network. |

```json
"statusLine": {"type": "command", "command": "\"C:\\path\\to\\c-usage-widget.exe\" --statusline"}
```

Per-model weekly limits are not available via statusLine.

## Notes

- Cost is an estimate from a built-in price table (date in `PRICE_AS_OF` in `core/src/pricing.rs`) and covers this PC's logs only.
- Tokens and costs exclude Advisor usage, which is not written to local logs.

## Build from source

Requires Rust 1.94+, [Bun](https://bun.sh) and `cargo install tauri-cli --version '^2'`.

```powershell
cd ui; bun install; bun run build; cd ..
cargo tauri build --no-bundle
```

The exe is `src-tauri/target/release/c-usage-widget.exe`. `bun run dev` in `ui/` shows sample data in a browser.

## More

[SECURITY.md](SECURITY.md) | [CONTRIBUTING.md](CONTRIBUTING.md) | MIT, see [LICENSE](LICENSE)
