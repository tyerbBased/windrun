use crate::i18n::{self, Key, Lang};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Launch,
    Essentials,
    Install,
    Uninstall,
    Settings,
    Power,
    PowerTimer,
    Ai,
    Chats,
}

impl Mode {
    pub fn index(self) -> u8 {
        match self {
            Mode::Launch => 0,
            Mode::Essentials => 1,
            Mode::Install => 2,
            Mode::Uninstall => 3,
            Mode::Settings => 4,
            Mode::Power => 5,
            Mode::PowerTimer => 6,
            Mode::Ai => 7,
            Mode::Chats => 8,
        }
    }

    pub fn from_index(value: u8) -> Option<Self> {
        Some(match value {
            0 => Mode::Launch,
            1 => Mode::Essentials,
            2 => Mode::Install,
            3 => Mode::Uninstall,
            4 => Mode::Settings,
            5 => Mode::Power,
            6 => Mode::PowerTimer,
            7 => Mode::Ai,
            8 => Mode::Chats,
            _ => return None,
        })
    }

    /// Window content size in logical pixels.
    pub fn size(self) -> (i32, i32) {
        match self {
            Mode::Launch => (720, 480),
            Mode::Essentials => (420, 414),
            Mode::Install => (760, 488),
            Mode::Uninstall => (760, 463),
            Mode::Settings => (620, 500),
            Mode::Power => (440, 400),
            Mode::PowerTimer => (500, 330),
            Mode::Ai => (760, 560),
            Mode::Chats => (760, 488),
        }
    }

    pub fn title(self, lang: Lang) -> &'static str {
        let key = match self {
            Mode::Launch => Key::TitleLaunch,
            Mode::Essentials => Key::TitleEssentials,
            Mode::Install => Key::TitleInstall,
            Mode::Uninstall => Key::TitleUninstall,
            Mode::Settings => Key::TitleSettings,
            Mode::Power => Key::TitlePower,
            Mode::PowerTimer => Key::TitlePowerTimer,
            Mode::Ai => Key::TitleAi,
            Mode::Chats => Key::TitleChats,
        };
        i18n::t(lang, key)
    }
}
