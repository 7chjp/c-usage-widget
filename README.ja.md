# c-usage-widget

Claude Code のプラン使用量（5時間枠、週次枠、トークン、金額）を表示する Windows のタスクトレイ常駐ウィジェットです。

[English](README.md) | 日本語

非公式のコミュニティツールです。Anthropic とは関係ありません。

<table><tr>
    <td valign="top"><img src="images/theme-neon.png" alt="Neon テーマ、日本語 UI、上限間近の枠、カレンダー、メインとサブのモデル別の内訳（サンプルデータ）" width="270"></td>
    <td valign="top"><img src="images/theme-terracotta.png" alt="Terracotta テーマ、英語 UI（サンプルデータ）" width="270"></td>
    <td valign="top"><img src="images/theme-system.png" alt="システムのテーマ（Windows に合わせる。ライトの例）。枠と日ごとのトークンの推移だけを表示した画面（サンプルデータ）" width="270"></td>
</tr></table>

## 機能

- 5時間枠と週次枠の使用率、リセット時刻、このペースの見込みを表示します。トレイアイコンにも使用率を出し、しきい値で通知します
- トークン量の推移（日・週・月）、カレンダー、曜日と時間帯のヒートマップ
- モデル、メインとサブエージェント、会話、プロジェクトごとの内訳
- キャッシュ命中率と節約額、API 換算の月額とプラン料金の差（USD / JPY）
- Windows と動作中の WSL のログを読みます。配色は5種類です（初期値はシステム）
- 統計の書き出し（JSON、Markdown）で Claude Code の設定を見直せます（β版）
- 日本語と英語の UI（設定で切り替え）

## インストール

1. [Releases](../../releases) から `c-usage-widget.exe` をダウンロードし、置き場所を決めて実行します。
2. `gh attestation verify .\c-usage-widget.exe --repo 7chjp/c-usage-widget` か `SHA256SUMS.txt` で確認できます。
3. exe は署名されていないので、SmartScreen が警告します。「詳細情報」から「実行」を選びます。

必要なもの:

- Windows 10/11（WebView2）
- Pro か Max で Claude Code にログイン済みの環境。ログインがなければ枠は出ませんが、ログの集計は使えます

トレイアイコンを押すとパネルが開きます。見出しをつかんで動かし、左右の端で幅を変えられ、どちらも覚えます。ピンで開いたままにでき（既定でオン）、歯車が設定です。Claude Code はログを既定で30日で消します。長く見るには `~/.claude/settings.json` に `"cleanupPeriodDays": 365,` を足してください。

## 枠の使用率の取得

| 方法 | 内容 |
| ---- | ---- |
| ログイン情報のトークン（既定でオン） | Claude Code のローカルの OAuth トークンで、Anthropic の非公式の API を5分ごとに呼びます。トークンの更新、保存、ほかへの送信はしません。Anthropic の規約の解釈によっては認められないおそれがあるので、設定かトレイのメニューでオフにできます。 |
| statusLine（トークン不要） | 下の1行を Claude Code の `settings.json` に自分で足します。`--statusline` が Claude Code の JSON を標準入力から読んで値を保存します。通信はしません。 |

```json
"statusLine": {"type": "command", "command": "\"C:\\path\\to\\c-usage-widget.exe\" --statusline"}
```

statusLine ではモデル別の週枠は出ません。

## 注意

- 金額は内蔵の単価表（`core/src/pricing.rs` の `PRICE_AS_OF` の日付時点）による概算で、この PC のログだけが対象です。
- トークンと金額に Advisor の消費は含みません。ローカルのログに残らないためです。

## ソースからビルド

Rust 1.94 以上、[Bun](https://bun.sh)、`cargo install tauri-cli --version '^2'` が要ります。

```powershell
cd ui; bun install; bun run build; cd ..
cargo tauri build --no-bundle
```

exe は `src-tauri/target/release/c-usage-widget.exe` に出ます。`ui/` で `bun run dev` すると、ブラウザでサンプルデータの画面を見られます。

## そのほか

[SECURITY.md](SECURITY.md) | [CONTRIBUTING.md](CONTRIBUTING.md) | MIT（[LICENSE](LICENSE)）
