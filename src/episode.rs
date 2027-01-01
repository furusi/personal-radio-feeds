//! エピソードのデータ型（キャッシュ形式）。

use serde::{Deserialize, Serialize};

/// キャッシュ（data/episodes.json）の1件。Python版と互換の形式。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Episode {
    pub(crate) id: u64,
    pub(crate) show: Option<String>,
    pub(crate) title: String,
    pub(crate) link: String,
    pub(crate) mp3: Option<String>,
    #[serde(default)]
    pub(crate) published: Option<String>,
    #[serde(default)]
    pub(crate) description: Option<String>,
    #[serde(default)]
    pub(crate) image: Option<String>,
    #[serde(default)]
    pub(crate) length: Option<u64>,
    #[serde(default)]
    pub(crate) duration_secs: Option<u64>,
    /// 記事ページのヘッダー画像（og:image等）。APIには無いため記事HTMLから取得する。
    #[serde(default)]
    pub(crate) header_image: Option<String>,
    /// 1記事に複数音声がある場合の分割番号（1始まり）
    #[serde(default = "default_part")]
    pub(crate) part: u32,
    /// 再生時間・ヘッダー画像の補完を試みた回数。
    /// 失敗し続ける回が補完枠を占有しないよう、回数の少ない順に処理する。
    #[serde(default, skip_serializing_if = "is_zero")]
    pub(crate) backfill_attempts: u32,
    /// 記事の最終更新日時（APIの modified_gmt）。更新検知に使う。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) modified_gmt: Option<String>,
    /// 記事に付いているタグID。番組タグによる判定に使う。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) tags: Vec<u64>,
}

fn is_zero(value: &u32) -> bool {
    *value == 0
}

fn default_part() -> u32 {
    1
}
