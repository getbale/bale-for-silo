//! The font family for what a script's own fonts don't have. The system picks one per character,
//! which mixes faces within a line: on an English console Simplified Chinese came out partly in Yu
//! Gothic UI (Japanese letter forms) and partly in JhengHei UI (Traditional ones). The whole script
//! tells its language, so the renderer's default family is set from it; libass looks there before it
//! asks the system.

use std::ffi::CStr;

/// The family of a script that needs no other.
pub const DEFAULT_FAMILY: &CStr = c"Arial";
const JAPANESE: &CStr = c"Yu Gothic UI";
const SIMPLIFIED_CHINESE: &CStr = c"Microsoft YaHei UI";
const TRADITIONAL_CHINESE: &CStr = c"Microsoft JhengHei UI";

/// The default family for an ASS script's events, by the language most of their text is in.
/// Whatever is missing on the system, the system's own choice stands in for.
pub fn family_for(script: &[u8]) -> &'static CStr {
    let letters = Letters::of(&String::from_utf8_lossy(script));
    // Characters only Chinese writes are a tenth of its text and none of Japanese, which tells the
    // two apart even in a file that has both. A few signs in another language's file don't count.
    let only_chinese = letters.simplified + letters.traditional;
    if only_chinese * 50 >= letters.han.max(1) && letters.han * 10 >= letters.other {
        return if letters.simplified >= letters.traditional {
            SIMPLIFIED_CHINESE
        } else {
            TRADITIONAL_CHINESE
        };
    }
    // Karaoke lines don't make a translated file Japanese.
    if letters.kana * 5 >= letters.han.max(1) && letters.han + letters.kana > letters.other {
        return JAPANESE;
    }
    DEFAULT_FAMILY
}

/// How many letters of each kind a script's events show.
#[derive(Debug, Default, PartialEq)]
struct Letters {
    /// Chinese characters, of any language.
    han: usize,
    /// Of those, the ones only Simplified or only Traditional Chinese writes.
    simplified: usize,
    traditional: usize,
    kana: usize,
    other: usize,
}

impl Letters {
    fn of(script: &str) -> Letters {
        let mut letters = Letters::default();
        for line in script.lines() {
            let event = line.strip_prefix("Dialogue:");
            if let Some(text) = event.and_then(|event| event.splitn(10, ',').nth(9)) {
                letters.add(text);
            }
        }
        letters
    }

    /// Counts an event's text without its override blocks and escapes (`\N`, `\h`).
    fn add(&mut self, text: &str) {
        let mut chars = text.chars();
        while let Some(c) = chars.next() {
            match c {
                '{' => while chars.next().is_some_and(|c| c != '}') {},
                '\\' => {
                    chars.next();
                }
                '\u{3041}'..='\u{30FF}' => self.kana += 1,
                '\u{3400}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}' | '\u{20000}'..='\u{323AF}' => {
                    self.han += 1;
                    self.simplified += usize::from(is_only_simplified(c));
                    self.traditional += usize::from(is_only_traditional(c));
                }
                c => self.other += usize::from(c.is_alphabetic()),
            }
        }
    }
}

/// Frequent characters of Simplified Chinese that neither Traditional Chinese nor Japanese writes.
#[rustfmt::skip]
fn is_only_simplified(c: char) -> bool {
    matches!(
        c,
        '们' | '这' | '说' | '时' | '对' | '为' | '过' | '还' | '见' | '开' | '关' | '门' | '问' | '间' | '话'
            | '语' | '请' | '谢' | '让' | '认' | '识' | '谁' | '该' | '给' | '经' | '现' | '钱' | '长' | '东' | '车'
            | '马' | '爱' | '亲' | '觉' | '应' | '样' | '种' | '从' | '吗' | '边' | '听' | '读' | '电' | '视' | '脑'
            | '气' | '带' | '头'
    )
}

/// The same for Traditional Chinese.
#[rustfmt::skip]
fn is_only_traditional(c: char) -> bool {
    matches!(
        c,
        '們' | '這' | '說' | '對' | '沒' | '國' | '會' | '來' | '關' | '讓' | '經' | '點' | '錢' | '覺' | '應'
            | '樣' | '從' | '嗎' | '聽' | '讀' | '寫' | '腦' | '氣' | '麼' | '學' | '實' | '發' | '當' | '帶' | '兩'
            | '樂' | '變' | '總' | '醫' | '轉' | '歡' | '黃'
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn script(lines: &[&str]) -> String {
        let events: String = lines
            .iter()
            .map(|text| format!("Dialogue: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,{text}\n"))
            .collect();
        format!(
            "[Script Info]\nTitle: 这是标题\n\n[V4+ Styles]\n\n[Events]\nComment: 0,0,0,0,0,0,0,0,0,这\n{events}"
        )
    }

    fn family(lines: &[&str]) -> &'static CStr {
        family_for(script(lines).as_bytes())
    }

    #[test]
    fn chinese_gets_the_face_of_its_script() {
        let simplified = ["你好，这是我们的家。", "你在说什么？", "没关系，走吧。"];
        assert_eq!(family(&simplified), SIMPLIFIED_CHINESE);
        let traditional = ["你好，這是我們的家。", "你在說什麼？", "沒關係，走吧。"];
        assert_eq!(family(&traditional), TRADITIONAL_CHINESE);
    }

    #[test]
    fn a_second_language_in_the_file_does_not_hide_the_first() {
        let english = [
            "你在说什么？\\NWhat on earth are you talking about?",
            "没关系，走吧。\\NNever mind, let's go.",
        ];
        assert_eq!(family(&english), SIMPLIFIED_CHINESE);
        let japanese = [
            "你在说什么？\\N何を言っているんですか？",
            "没关系，我们走吧。\\N大丈夫、行きましょう。",
        ];
        assert_eq!(family(&japanese), SIMPLIFIED_CHINESE);
    }

    #[test]
    fn japanese_gets_its_own_face() {
        assert_eq!(
            family(&[
                "こんにちは、世界。",
                "これは日本語の字幕です。",
                "東京へ行きます"
            ]),
            JAPANESE
        );
        assert_eq!(family(&["カタカナ"]), JAPANESE);
    }

    #[test]
    fn other_languages_keep_the_default() {
        for lines in [
            &["Hello there."][..],
            &["Привет, мир", "Γειά σου"],
            &["안녕하세요, 세계.", "한국어 자막입니다"],
            &["שלום עולם", "مرحبا بالعالم"],
            // A Chinese sign and a Japanese song in an English file.
            &[
                "He went to the market this morning and never came back.",
                "{\\an8}这",
                "Not even a letter, nothing at all.",
            ],
            &[
                "He went to the market this morning.",
                "{\\k20}さ{\\k20}く{\\k20}ら",
                "And he never came back again.",
            ],
            // Chinese characters that say nothing about the language.
            &["一二三"],
            &[],
        ] {
            assert_eq!(family(lines), DEFAULT_FAMILY, "{lines:?}");
        }
        assert_eq!(family_for(b"\xFF\xFEnot a script"), DEFAULT_FAMILY);
    }

    #[test]
    fn only_shown_letters_count() {
        let letters = Letters::of(&script(&["{\\fnArial这}你\\N好\\hか{\\i1", "a, b, 说"]));
        assert_eq!(
            letters,
            Letters {
                han: 3,
                simplified: 1,
                traditional: 0,
                kana: 1,
                other: 2
            }
        );
    }

    #[test]
    fn no_character_is_in_both_lists() {
        for c in '\u{3400}'..='\u{9FFF}' {
            assert!(!(is_only_simplified(c) && is_only_traditional(c)), "{c}");
        }
    }
}
