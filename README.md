# 個人用ポッドキャストフィード

[オモコロ](https://omocoro.jp/radio/)で一般公開されているWebラジオを、
iPhone / Mac のポッドキャストアプリで購読するための、**非公式・個人利用**の
RSSフィード生成ツールです。

## 方針

- 音声ファイルは一切コピー・再ホストしません。フィードの enclosure は
  公式MP3へのリンクのみです。
- フィードにはタイトル・日付・公式記事ページへのリンクだけを入れます。
- 有料会員限定コンテンツは対象にしません（一般公開のラジオ記事のみ）。
- `itunes:block` を付け、ポッドキャストディレクトリへの掲載を防ぎます。
- サイト側には `noindex` と robots.txt を置き、検索に載らないようにします。
- 取得は公式の WordPress REST API から、1日1回・低頻度で行います。
  全件取得でも100件ずつ約31リクエストです。全件取得時はカテゴリ「連載」も走査します（匿名ラジオ初期回など、ラジオカテゴリができる前の回はこちらにあるため）。
- 公式RSSフィードの enclosure には前回分の音声を指す不整合があったため使わず、
  記事本文中のダウンロードリンクを使います。
- 権利者から停止の要請があった場合は、速やかに公開を停止してください。

## 番組

| フィード | 番組 |
|---|---|
| `feeds/tokumei.xml` | ARuFa・恐山の匿名ラジオ |
| `feeds/onsei-hoso.xml` | マンスーン・ヤスミノの音声放送 |
| `feeds/mongol-night-fever.xml` | ラジオ・モンゴルナイトフィーバー |
| `feeds/omocoro-watch.xml` | ニュース！オモコロウォッチ！ |
| `feeds/ariccha-ari.xml` | ありっちゃありシリーズ（アワー／スパーク／梵／YEAH！） |
| `feeds/kamamiku.xml` | かまみく（かまってみくのしん、ながみくを含む） |
| `feeds/iuteruma.xml` | 長島・加藤のイうてるマにイっちゃってる（終了） |
| `feeds/radio-mangaken.xml` | ラジオ漫画犬（終了） |
| `feeds/furakoto.xml` | 店長・リックェのフラコト（終了） |
| `feeds/pakupaku.xml` | たかや・マンスーンのパクパクラジオ（終了） |
| `feeds/radio-kgb.xml` | 加藤・ギャラクシーのラジオKGB（終了） |
| `feeds/shimoda-tetsuya.xml` | シモダテツヤと私（終了） |
| `feeds/soldier-radio.xml` | ソルジャーラジオ（終了） |
| `feeds/noda-ramu.xml` | 野田せいぞとらむ屋敷のラジオ（一般公開分） |
| `feeds/sonota.xml` | その他・単発ラジオ |

各フィードには、その番組の全エピソードが入ります。
1記事に複数の音声ファイルがある場合は、エピソードを分割して入れます
（タイトルに「（その1）」などを付け、公開日時は1分ずつずらして並び順を保ちます）。
音声リンクが後から追加された記事も、走査時に検出して取り込みます。
エピソード画像には各回の記事ヘッダー画像（og:image）を使います。
APIには含まれないため記事HTMLから取得し、過去分は漸進的に補完します。
ヘッダー画像が無い回は記事本文中の画像、それも無ければチャンネル画像が
表示されます。画像はコピーせず公式URLを参照します。
チャンネル画像には最新エピソードのヘッダー画像を使います。
再生時間とファイルサイズは、MP3の先頭64KBだけをRangeリクエストで取得して
求めます（全ダウンロードはしません）。過去分は1回の実行で100件ずつ
漸進的に補完します。

## セットアップ（GitHub）

1. 公開リポジトリを作成し、この一式を push する。
   リポジトリ名は番組名を含まないもの（例: `personal-radio-feeds`）がおすすめ。
2. リポジトリの **Settings → Pages** で、
   Source を「Deploy from a branch」、Branch を `main` / `/docs` に設定する。
3. **Actions** タブ →「Update podcast feeds」→「Run workflow」で初回実行する。
   - `pages`: `40`（全件取得。1ページ=100件、ラジオ記事は約3000件）
   - `skip_length`: チェックする（MP3へのHEADリクエストを省略）
4. 実行が終わると `docs/feeds/*.xml` がコミットされ、Pagesに公開される。
   以後は毎日 00:30 (JST) に自動で新着分だけが追加される。

## ポッドキャストアプリへの登録

フィードURLは次の形になります。

```
https://<GitHubユーザー名>.github.io/<リポジトリ名>/feeds/tokumei.xml
```

- **iPhone（Apple Podcasts）**: ライブラリ → 右上の「…」→「URLで番組をフォロー」
  → URLを貼り付け
- **Mac（Apple Podcasts）**: ファイル →「URLで番組をフォロー…」→ URLを貼り付け

全エピソードが入っているので、登録直後に自動ダウンロードが走らないよう、
番組ごとの設定で「エピソードのダウンロード」を「最新のみ」などに
しておくのがおすすめです。

## ローカル実行

```sh
# 新着のみ（直近100件を確認）
cargo run --release -- --base-url https://<user>.github.io/<repo>

# 全件取得
cargo run --release -- --pages 40 --skip-length --base-url https://<user>.github.io/<repo>

# 取得せず、キャッシュからフィードだけ再生成
cargo run --release -- --pages 0 --base-url https://<user>.github.io/<repo>
```

取得済みエピソードは `data/episodes.json` にキャッシュされ、再取得しません。
中断しても、再実行すれば続きから取得します。

カバー画像（`docs/feeds/*.png`）は番組名だけの自作画像です。
差し替えたい場合は同じファイル名で置き換えてください。

## 番組を追加・変更する

`src/shows.rs` の `SHOWS` に、タイトルの判定キーワードと番組情報を追加してください。
番組を追加したら、カバー画像 `docs/feeds/<slug>.png` も用意してください。判定に一致しなかったエピソードは、実行ログの末尾に
`? タイトル` の形で表示されます。
