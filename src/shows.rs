//! 番組の定義と、タイトルによる番組判定。

pub(crate) struct Show {
    pub(crate) slug: &'static str,
    pub(crate) title: &'static str,
    pub(crate) author: &'static str,
    pub(crate) description: &'static str,
    /// タイトルに含まれるキーワードで判定する。改名した番組は前身も同じ番組として扱う。
    pub(crate) keywords: &'static [&'static str],
}

pub(crate) const SHOWS: &[Show] = &[
    Show {
        slug: "tokumei",
        title: "ARuFa・恐山の匿名ラジオ",
        author: "ARuFa / ダ・ヴィンチ・恐山",
        description: "ARuFaとダ・ヴィンチ・恐山の匿名ラジオ。非公式・個人利用のフィードです。公式ページ: https://omocoro.jp/radio/",
        keywords: &["匿名ラジオ"],
    },
    Show {
        slug: "onsei-hoso",
        title: "マンスーン・ヤスミノの音声放送",
        author: "マンスーン / ヤスミノ",
        description: "マンスーンとヤスミノの音声放送。非公式・個人利用のフィードです。公式ページ: https://omocoro.jp/radio/",
        keywords: &["音声放送"],
    },
    Show {
        slug: "mongol-night-fever",
        title: "ラジオ・モンゴルナイトフィーバー",
        author: "モンゴルナイフ / 山口むつお / ヤスミノ",
        description: "ラジオ・モンゴルナイトフィーバー。非公式・個人利用のフィードです。公式ページ: https://omocoro.jp/radio/",
        keywords: &["モンゴルナイトフィーバー"],
    },
    Show {
        slug: "omocoro-watch",
        title: "ニュース！オモコロウォッチ！",
        author: "永田 / 原宿 / ダ・ヴィンチ・恐山",
        description: "ニュース！オモコロウォッチ！。非公式・個人利用のフィードです。公式ページ: https://omocoro.jp/radio/",
        keywords: &["オモコロウォッチ"],
    },
    Show {
        slug: "ariccha-ari",
        title: "ありっちゃありスパークYEAH！",
        author: "原宿 / 室木おすし",
        description: "原宿と室木おすしのありっちゃありシリーズ（アワー／スパーク／スパーク・梵／スパークYEAH！）。非公式・個人利用のフィードです。公式ページ: https://omocoro.jp/radio/",
        keywords: &["ありっちゃあり"],
    },
    Show {
        slug: "kamamiku",
        title: "かまみく",
        author: "かまど / みくのしん",
        description: "かまどとみくのしんのかまみく（前身のかまってみくのしん、ながみくを含む）。非公式・個人利用のフィードです。公式ページ: https://omocoro.jp/radio/",
        keywords: &["かまみく", "かまってみくのしん", "ながみく"],
    },
    // ---- 終了した番組 ----
    Show {
        slug: "iuteruma",
        title: "長島・加藤のイうてるマにイっちゃってる",
        author: "長島 / 加藤",
        description: "長島と加藤のイうてるマにイっちゃってる（終了）。非公式・個人利用のフィードです。公式ページ: https://omocoro.jp/radio/",
        keywords: &["イうてるマにイっちゃってる"],
    },
    Show {
        slug: "radio-mangaken",
        title: "ラジオ漫画犬",
        author: "オモコロ",
        description: "ラジオ漫画犬（漂流編／血道編／咆哮編、終了）。非公式・個人利用のフィードです。公式ページ: https://omocoro.jp/radio/",
        keywords: &["ラジオ漫画犬"],
    },
    Show {
        slug: "furakoto",
        title: "店長・リックェのフラコト",
        author: "店長 / リックェ",
        description: "店長とリックェのフラコト（終了）。非公式・個人利用のフィードです。公式ページ: https://omocoro.jp/radio/",
        keywords: &["店長・リックェ"],
    },
    Show {
        slug: "pakupaku",
        title: "たかや・マンスーンのパクパクラジオ",
        author: "たかや / マンスーン",
        description: "たかやとマンスーンのパクパクラジオ（終了）。非公式・個人利用のフィードです。公式ページ: https://omocoro.jp/radio/",
        keywords: &["パクパクラジオ", "パクｐ"],
    },
    Show {
        slug: "radio-kgb",
        title: "加藤・ギャラクシーのラジオKGB",
        author: "加藤 / ギャラクシー",
        description: "加藤とギャラクシーのラジオKGB（終了）。非公式・個人利用のフィードです。公式ページ: https://omocoro.jp/radio/",
        keywords: &["ラジオKGB"],
    },
    Show {
        slug: "shimoda-tetsuya",
        title: "シモダテツヤと私",
        author: "シモダテツヤ / ヨッピー / 地獄のミサワ",
        description: "シモダテツヤと私（終了）。非公式・個人利用のフィードです。公式ページ: https://omocoro.jp/radio/",
        keywords: &["シモダテツヤと私"],
    },
    Show {
        slug: "soldier-radio",
        title: "ソルジャーラジオ",
        author: "オモコロ",
        description: "ソルジャーラジオ（終了）。非公式・個人利用のフィードです。公式ページ: https://omocoro.jp/radio/",
        keywords: &["ソルジャーラジオ"],
    },
    Show {
        slug: "noda-ramu",
        title: "野田せいぞとらむ屋敷のラジオ",
        author: "野田せいぞ / らむ屋敷",
        description: "野田せいぞとらむ屋敷のラジオ（一般公開された記念回など）。非公式・個人利用のフィードです。公式ページ: https://omocoro.jp/radio/",
        keywords: &["野田せいぞとらむ屋敷のラジオ"],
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
    },
];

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
