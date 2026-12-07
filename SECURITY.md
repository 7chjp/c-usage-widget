# Security Policy

## Reporting a vulnerability

Please report vulnerabilities through GitHub Private vulnerability reporting (the "Report a vulnerability" button under the Security tab). Do not open a public issue for security problems.

This is a personal project. Responses are best-effort, with no guaranteed timeline.

## Supported versions

Only the latest release is supported.

## What the app touches

- It reads Claude Code's local logs (`~/.claude/projects/**`, on Windows and in WSL) to count tokens and cost. Nothing from the logs is sent anywhere.
- With the "read login token" option on (the default), it reads Claude Code's local OAuth token and calls Anthropic's usage endpoint, and nothing else. The token is never stored by the app or sent to any other destination. Turning the option off stops the app from opening the credentials file.
- The statusline fallback (`<exe> --statusline`) writes the `rate_limits` values Claude Code passes to it into a file in the app's local data folder. That data stays on your PC.
- The app does not modify Claude Code's settings.

## 日本語

脆弱性は公開の Issue ではなく、GitHub の Private vulnerability reporting から報告してください。個人のプロジェクトなので、対応は可能な範囲で行います。サポートするのは最新のリリースだけです。

アプリが触るもの: Claude Code のログ（このPCの中、外に送りません）。「ログイン情報で枠を取得」がオン（既定）のときは、Claude Code のローカルの OAuth トークンを読み、Anthropic の使用量の窓口だけに問い合わせます。トークンは保存せず、ほかへ送りません。オフにすると認証情報のファイルを開きません。statusline の値はこのPCの中のファイルにだけ残ります。
