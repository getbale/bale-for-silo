//! The keys and buttons that `key`, `press` and `type` know, by their names.

/// What Windows calls its keys (`Windows.System.VirtualKey`), by their numbers.
const NAMES: &[(i32, &str)] = &[
    (0, "None"),
    (1, "LeftButton"),
    (2, "RightButton"),
    (3, "Cancel"),
    (4, "MiddleButton"),
    (5, "XButton1"),
    (6, "XButton2"),
    (8, "Back"),
    (9, "Tab"),
    (12, "Clear"),
    (13, "Enter"),
    (16, "Shift"),
    (17, "Control"),
    (18, "Menu"),
    (19, "Pause"),
    (20, "CapitalLock"),
    (21, "Kana"),
    (21, "Hangul"),
    (22, "ImeOn"),
    (23, "Junja"),
    (24, "Final"),
    (25, "Hanja"),
    (25, "Kanji"),
    (26, "ImeOff"),
    (27, "Escape"),
    (28, "Convert"),
    (29, "NonConvert"),
    (30, "Accept"),
    (31, "ModeChange"),
    (32, "Space"),
    (33, "PageUp"),
    (34, "PageDown"),
    (35, "End"),
    (36, "Home"),
    (37, "Left"),
    (38, "Up"),
    (39, "Right"),
    (40, "Down"),
    (41, "Select"),
    (42, "Print"),
    (43, "Execute"),
    (44, "Snapshot"),
    (45, "Insert"),
    (46, "Delete"),
    (47, "Help"),
    (48, "Number0"),
    (49, "Number1"),
    (50, "Number2"),
    (51, "Number3"),
    (52, "Number4"),
    (53, "Number5"),
    (54, "Number6"),
    (55, "Number7"),
    (56, "Number8"),
    (57, "Number9"),
    (65, "A"),
    (66, "B"),
    (67, "C"),
    (68, "D"),
    (69, "E"),
    (70, "F"),
    (71, "G"),
    (72, "H"),
    (73, "I"),
    (74, "J"),
    (75, "K"),
    (76, "L"),
    (77, "M"),
    (78, "N"),
    (79, "O"),
    (80, "P"),
    (81, "Q"),
    (82, "R"),
    (83, "S"),
    (84, "T"),
    (85, "U"),
    (86, "V"),
    (87, "W"),
    (88, "X"),
    (89, "Y"),
    (90, "Z"),
    (91, "LeftWindows"),
    (92, "RightWindows"),
    (93, "Application"),
    (95, "Sleep"),
    (96, "NumberPad0"),
    (97, "NumberPad1"),
    (98, "NumberPad2"),
    (99, "NumberPad3"),
    (100, "NumberPad4"),
    (101, "NumberPad5"),
    (102, "NumberPad6"),
    (103, "NumberPad7"),
    (104, "NumberPad8"),
    (105, "NumberPad9"),
    (106, "Multiply"),
    (107, "Add"),
    (108, "Separator"),
    (109, "Subtract"),
    (110, "Decimal"),
    (111, "Divide"),
    (112, "F1"),
    (113, "F2"),
    (114, "F3"),
    (115, "F4"),
    (116, "F5"),
    (117, "F6"),
    (118, "F7"),
    (119, "F8"),
    (120, "F9"),
    (121, "F10"),
    (122, "F11"),
    (123, "F12"),
    (124, "F13"),
    (125, "F14"),
    (126, "F15"),
    (127, "F16"),
    (128, "F17"),
    (129, "F18"),
    (130, "F19"),
    (131, "F20"),
    (132, "F21"),
    (133, "F22"),
    (134, "F23"),
    (135, "F24"),
    (136, "NavigationView"),
    (137, "NavigationMenu"),
    (138, "NavigationUp"),
    (139, "NavigationDown"),
    (140, "NavigationLeft"),
    (141, "NavigationRight"),
    (142, "NavigationAccept"),
    (143, "NavigationCancel"),
    (144, "NumberKeyLock"),
    (145, "Scroll"),
    (160, "LeftShift"),
    (161, "RightShift"),
    (162, "LeftControl"),
    (163, "RightControl"),
    (164, "LeftMenu"),
    (165, "RightMenu"),
    (166, "GoBack"),
    (167, "GoForward"),
    (168, "Refresh"),
    (169, "Stop"),
    (170, "Search"),
    (171, "Favorites"),
    (172, "GoHome"),
    (195, "GamepadA"),
    (196, "GamepadB"),
    (197, "GamepadX"),
    (198, "GamepadY"),
    (199, "GamepadRightShoulder"),
    (200, "GamepadLeftShoulder"),
    (201, "GamepadLeftTrigger"),
    (202, "GamepadRightTrigger"),
    (203, "GamepadDPadUp"),
    (204, "GamepadDPadDown"),
    (205, "GamepadDPadLeft"),
    (206, "GamepadDPadRight"),
    (207, "GamepadMenu"),
    (208, "GamepadView"),
    (209, "GamepadLeftThumbstickButton"),
    (210, "GamepadRightThumbstickButton"),
    (211, "GamepadLeftThumbstickUp"),
    (212, "GamepadLeftThumbstickDown"),
    (213, "GamepadLeftThumbstickRight"),
    (214, "GamepadLeftThumbstickLeft"),
    (215, "GamepadRightThumbstickUp"),
    (216, "GamepadRightThumbstickDown"),
    (217, "GamepadRightThumbstickRight"),
    (218, "GamepadRightThumbstickLeft"),
];

/// Space, which can't be typed as a character.
const SPACE: u16 = 32;

/// What is pressed and let go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// By the number that Windows has for it.
    Virtual(u16),
    /// A character, as one unit of UTF-16.
    Character(u16),
}

/// What the debug server presses.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Input {
    Button(Button),
    /// One after the other.
    Keys(Vec<Key>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Up,
    Down,
    Left,
    Right,
    A,
    B,
    Menu,
    View,
    LeftShoulder,
    RightShoulder,
    LeftTrigger,
    RightTrigger,
}

impl Button {
    pub fn of(name: &str) -> Option<Self> {
        Some(match name.to_ascii_lowercase().as_str() {
            "up" => Self::Up,
            "down" => Self::Down,
            "left" => Self::Left,
            "right" => Self::Right,
            "a" | "select" => Self::A,
            "b" | "back" => Self::B,
            "menu" => Self::Menu,
            "view" => Self::View,
            "lb" => Self::LeftShoulder,
            "rb" => Self::RightShoulder,
            "lt" => Self::LeftTrigger,
            "rt" => Self::RightTrigger,
            _ => return None,
        })
    }
}

/// A key's number, by its name or by the number itself.
pub fn number(name: &str) -> Option<i32> {
    let name = name.trim();
    let known = NAMES
        .iter()
        .find(|(_, known)| known.eq_ignore_ascii_case(name));
    known
        .map(|(number, _)| *number)
        .or_else(|| name.parse().ok())
}

/// A key's name, or its number if Windows has no name for it.
pub fn name(number: i32) -> String {
    let known = NAMES.iter().find(|(known, _)| *known == number);
    known.map_or_else(|| number.to_string(), |(_, name)| (*name).to_owned())
}

/// The text as a keyboard would type it.
pub fn typed(text: &str) -> Vec<Key> {
    text.encode_utf16()
        .map(|unit| match unit {
            SPACE => Key::Virtual(SPACE),
            unit => Key::Character(unit),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_goes_by_its_name_in_any_case_or_by_its_number() {
        for (text, number) in [
            ("enter", 13),
            ("Escape", 27),
            ("GAMEPADDPADDOWN", 204),
            ("f5", 116),
            ("none", 0),
            ("Kana", 21),
            ("250", 250),
            (" 13 ", 13),
        ] {
            assert_eq!(super::number(text), Some(number), "{text}");
        }
        for text in ["", "nothing", "1.5", "enter,left"] {
            assert_eq!(super::number(text), None, "{text}");
        }
        assert_eq!((name(13), name(195)), ("Enter".into(), "GamepadA".into()));
        assert_eq!(name(250), "250");
    }

    #[test]
    fn every_button_has_a_name_and_two_have_another() {
        let names = [
            "up", "down", "left", "right", "a", "b", "menu", "view", "lb", "rb", "lt", "rt",
        ];
        for (place, name) in names.iter().enumerate() {
            let button = Button::of(name).unwrap();
            assert_eq!(
                names.iter().position(|n| Button::of(n) == Some(button)),
                Some(place)
            );
            assert_eq!(Button::of(&name.to_uppercase()), Some(button));
        }
        assert_eq!(Button::of("select"), Some(Button::A));
        assert_eq!(Button::of("Back"), Some(Button::B));
        assert_eq!(Button::of("x"), None);
    }

    #[test]
    fn a_text_is_typed_unit_by_unit_with_the_space_key_for_a_space() {
        assert_eq!(
            typed("é 😀"),
            [
                Key::Character(0xE9),
                Key::Virtual(32),
                Key::Character(0xD83D),
                Key::Character(0xDE00)
            ]
        );
    }
}
