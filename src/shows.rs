//! 番組の定義と、タイトルによる番組判定。

pub(crate) struct Show {
    pub(crate) slug: &'static str,
    pub(crate) title: &'static str,
    pub(crate) author: &'static str,
    pub(crate) description: &'static str,
    /// タイトルに含まれるキーワードで判定する。改名した番組は前身も同じ番組として扱う。
    pub(crate) keywords: &'static [&'static str],
    /// 番組タグのID。タグ判定をタイトル判定より優先する。
    pub(crate) tag_ids: &'static [u64],
}

pub(crate) const SHOWS: &[Show] = &[
    Show {
        slug: "tokumei",
        title: "ARuFa・恐山の匿名ラジオ",
        author: "ARuFa / ダ・ヴィンチ・恐山",
        description: "ARuFaとダ・ヴィンチ・恐山の匿名ラジオ。非公式・個人利用のフィードです。公式ページ: https://omocoro.jp/radio/",
        keywords: &["匿名ラジオ"],
        tag_ids: &[472],
    },
    Show {
        slug: "onsei-hoso",
        title: "マンスーン・ヤスミノの音声放送",
        author: "マンスーン / ヤスミノ",
        description: "マンスーンとヤスミノの音声放送。非公式・個人利用のフィードです。公式ページ: https://omocoro.jp/radio/",
        keywords: &["音声放送"],
        tag_ids: &[2470],
    },
    Show {
        slug: "mongol-night-fever",
        title: "ラジオ・モンゴルナイトフィーバー",
        author: "モンゴルナイフ / 山口むつお / ヤスミノ",
        description: "ラジオ・モンゴルナイトフィーバー。非公式・個人利用のフィードです。公式ページ: https://omocoro.jp/radio/",
        keywords: &["モンゴルナイトフィーバー"],
        tag_ids: &[902],
    },
    Show {
        slug: "omocoro-watch",
        title: "ニュース！オモコロウォッチ！",
        author: "永田 / 原宿 / ダ・ヴィンチ・恐山",
        description: "ニュース！オモコロウォッチ！。非公式・個人利用のフィードです。公式ページ: https://omocoro.jp/radio/",
        keywords: &["オモコロウォッチ"],
        tag_ids: &[2543],
    },
    Show {
        slug: "ariccha-ari",
        title: "ありっちゃありスパークYEAH！",
        author: "原宿 / 室木おすし",
        description: "原宿と室木おすしのありっちゃありシリーズ（アワー／スパーク／スパーク・梵／スパークYEAH！）。非公式・個人利用のフィードです。公式ページ: https://omocoro.jp/radio/",
        keywords: &["ありっちゃあり"],
        tag_ids: &[449, 1089],
    },
    Show {
        slug: "kamamiku",
        title: "かまみく",
        author: "かまど / みくのしん",
        description: "かまどとみくのしんのかまみく（前身のかまってみくのしん、ながみくを含む）。非公式・個人利用のフィードです。公式ページ: https://omocoro.jp/radio/",
        keywords: &["かまみく", "かまってみくのしん", "ながみく"],
        tag_ids: &[2760, 670, 2731],
    },
    // ---- 終了した番組 ----
    Show {
        slug: "iuteruma",
        title: "長島・加藤のイうてるマにイっちゃってる",
        author: "長島 / 加藤",
        description: "長島と加藤のイうてるマにイっちゃってる（終了）。非公式・個人利用のフィードです。公式ページ: https://omocoro.jp/radio/",
        keywords: &["イうてるマにイっちゃってる"],
        tag_ids: &[809],
    },
    Show {
        slug: "radio-mangaken",
        title: "ラジオ漫画犬",
        author: "オモコロ",
        description: "ラジオ漫画犬（漂流編／血道編／咆哮編、終了）。非公式・個人利用のフィードです。公式ページ: https://omocoro.jp/radio/",
        keywords: &["ラジオ漫画犬"],
        tag_ids: &[450],
    },
    Show {
        slug: "furakoto",
        title: "店長・リックェのフラコト",
        author: "店長 / リックェ",
        description: "店長とリックェのフラコト（終了）。非公式・個人利用のフィードです。公式ページ: https://omocoro.jp/radio/",
        keywords: &["店長・リックェ"],
        tag_ids: &[2615],
    },
    Show {
        slug: "pakupaku",
        title: "たかや・マンスーンのパクパクラジオ",
        author: "たかや / マンスーン",
        description: "たかやとマンスーンのパクパクラジオ（終了）。非公式・個人利用のフィードです。公式ページ: https://omocoro.jp/radio/",
        keywords: &["パクパクラジオ", "パクｐ"],
        tag_ids: &[779],
    },
    Show {
        slug: "radio-kgb",
        title: "加藤・ギャラクシーのラジオKGB",
        author: "加藤 / ギャラクシー",
        description: "加藤とギャラクシーのラジオKGB（終了）。非公式・個人利用のフィードです。公式ページ: https://omocoro.jp/radio/",
        keywords: &["ラジオKGB"],
        tag_ids: &[605],
    },
    Show {
        slug: "shimoda-tetsuya",
        title: "シモダテツヤと私",
        author: "シモダテツヤ / ヨッピー / 地獄のミサワ",
        description: "シモダテツヤと私（終了）。非公式・個人利用のフィードです。公式ページ: https://omocoro.jp/radio/",
        keywords: &["シモダテツヤと私"],
        tag_ids: &[728, 527],
    },
    Show {
        slug: "soldier-radio",
        title: "ソルジャーラジオ",
        author: "オモコロ",
        description: "ソルジャーラジオ（終了）。非公式・個人利用のフィードです。公式ページ: https://omocoro.jp/radio/",
        keywords: &["ソルジャーラジオ"],
        tag_ids: &[2570],
    },
    Show {
        slug: "noda-ramu",
        title: "野田せいぞとらむ屋敷のラジオ",
        author: "野田せいぞ / らむ屋敷",
        description: "野田せいぞとらむ屋敷のラジオ（一般公開された記念回など）。非公式・個人利用のフィードです。公式ページ: https://omocoro.jp/radio/",
        keywords: &["野田せいぞとらむ屋敷のラジオ"],
        tag_ids: &[2490],
    },
    Show {
        slug: "sonota",
        title: "オモコロ その他・単発ラジオ",
        author: "オモコロ",
        description: "シャッフルコンビや感想ラジオなど、単発・特別回のまとめ。非公式・個人利用のフィードです。公式ページ: https://omocoro.jp/radio/",
        keywords: &[
            "シャッフルコンビ",
            "ペポペポラジオ",
            "結婚報告ラジオ",
            "感想ラジオ",
            "振り返りラジオ",
            "逆襲とアマゾネス",
            "彩雲の怒髪天",
            "ご報告",
            "スーちゃんミーちゃんシーちゃん",
        ],
        tag_ids: &[224],
    },
];

/// タグIDで番組を判定する。複数番組のタグが付いている場合は判定しない
/// （タイトル判定に委ねる）。
pub(crate) fn classify_by_tags(tags: &[u64]) -> Option<&'static str> {
    let mut matched: Option<&'static str> = None;
    for show in SHOWS {
        if show.tag_ids.iter().any(|id| tags.contains(id)) {
            if matched.is_some() {
                return None;
            }
            matched = Some(show.slug);
        }
    }
    matched
}

/// タグとタイトルから番組を判定する。タグ判定を優先するが、
/// シャッフルコンビは公式タグがホスト番組名で付いていても
/// 単発企画として「その他・単発」に残す。
pub(crate) fn classify_episode(tags: &[u64], title: &str) -> Option<&'static str> {
    if title.contains("シャッフルコンビ") {
        return Some("sonota");
    }
    classify_by_tags(tags).or_else(|| classify(title))
}

pub(crate) fn classify(title: &str) -> Option<&'static str> {
    SHOWS
        .iter()
        .find(|show| show.keywords.iter().any(|kw| title.contains(kw)))
        .map(|show| show.slug)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_classify_by_tags() {
        assert_eq!(classify_by_tags(&[462, 472]), Some("tokumei"));
        assert_eq!(classify_by_tags(&[670, 2760, 462]), Some("kamamiku"));
        assert_eq!(classify_by_tags(&[449, 1089, 462]), Some("ariccha-ari"));
        // 複数番組のタグが付いている場合はタイトル判定に委ねる
        assert_eq!(classify_by_tags(&[472, 2543]), None);
        assert_eq!(classify_by_tags(&[462]), None);
        assert_eq!(classify_by_tags(&[]), None);
        // シャッフルコンビはホスト番組のタグが付いていても「その他」
        assert_eq!(
            classify_episode(
                &[525, 450, 267],
                "【スペシャルウィーク】シャッフルコンビラジオ"
            ),
            Some("sonota")
        );
        assert_eq!(
            classify_episode(&[809, 462], "【088】イうてるマにイっちゃってる"),
            Some("iuteruma")
        );
    }

    #[test]
    fn test_classify() {
        assert_eq!(
            classify("【548】ARuFa・恐山の匿名ラジオ「x」"),
            Some("tokumei")
        );
        assert_eq!(
            classify("【359】マンスーン・ヤスミノの音声放送「x」"),
            Some("onsei-hoso")
        );
        assert_eq!(
            classify("【344】ラジオ・モンゴルナイトフィーバー 「x」"),
            Some("mongol-night-fever")
        );
        assert_eq!(
            classify("ニュース！オモコロウォッチ！201「x」"),
            Some("omocoro-watch")
        );
        assert_eq!(
            classify("ありっちゃありアワー122「x」"),
            Some("ariccha-ari")
        );
        assert_eq!(
            classify("ありっちゃありスパーク・梵108「x」"),
            Some("ariccha-ari")
        );
        assert_eq!(classify("【01】かまみく「x」"), Some("kamamiku"));
        assert_eq!(
            classify("【46】「くそラジオ」かまってみくのしんLove you"),
            Some("kamamiku")
        );
        assert_eq!(
            classify("【021】長島・加藤のイうてるマにイっちゃってる「x」"),
            Some("iuteruma")
        );
        assert_eq!(
            classify("ラジオ漫画犬漂流編24「x」"),
            Some("radio-mangaken")
        );
        assert_eq!(classify("【01】ながみく∞「x」"), Some("kamamiku"));
        assert_eq!(
            classify("【スペシャルウィーク】凸ノ・セブ山のシャッフルコンビラジオ"),
            Some("sonota")
        );
    }
}
