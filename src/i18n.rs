//! All user-visible strings live here. Every key has an English, Ukrainian and
//! Polish text. Templates that contain `{}` are filled with `fmt1`.

use serde::{Deserialize, Serialize};

pub const APP_NAME: &str = "WindRun";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    #[default]
    En,
    Uk,
    Pl,
}

impl Lang {
    /// Next language in the Settings cycle: English -> Ukrainian -> Polish.
    pub fn next(self) -> Self {
        match self {
            Lang::En => Lang::Uk,
            Lang::Uk => Lang::Pl,
            Lang::Pl => Lang::En,
        }
    }

    /// Name of the language written in that language.
    pub fn native_name(self) -> &'static str {
        match self {
            Lang::En => "English",
            Lang::Uk => "Українська",
            Lang::Pl => "Polski",
        }
    }
}

/// Replace the first `{}` in a template.
pub fn fmt1(template: &str, value: &str) -> String {
    template.replacen("{}", value, 1)
}

macro_rules! strings {
    ($($key:ident => [$en:expr, $uk:expr, $pl:expr]),* $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        #[allow(dead_code)]
        pub enum Key { $($key),* }

        pub fn t(lang: Lang, key: Key) -> &'static str {
            match key {
                $(Key::$key => match lang {
                    Lang::En => $en,
                    Lang::Uk => $uk,
                    Lang::Pl => $pl,
                }),*
            }
        }
    };
}

strings! {
    // Search lines
    SearchPlaceholder => ["Search apps, folders or math...", "Шукайте програми, папки або вирази...", "Szukaj aplikacji, folderów lub działań..."],
    SearchInstallPlaceholder => ["Search apps to install...", "Пошук програм для встановлення...", "Szukaj aplikacji do zainstalowania..."],
    SearchUninstallPlaceholder => ["Search installed apps...", "Пошук встановлених програм...", "Szukaj zainstalowanych aplikacji..."],
    SearchChatsPlaceholder => ["Search AI chats...", "Пошук чатів з ШІ...", "Szukaj czatów z AI..."],
    ReplyPlaceholder => ["Type a follow-up and press Enter...", "Напишіть продовження та натисніть Enter...", "Napisz kolejną wiadomość i naciśnij Enter..."],

    // Generic
    Back => ["Back", "Назад", "Wstecz"],
    Loading => ["Loading...", "Завантаження...", "Ładowanie..."],
    NoResults => ["No results", "Нічого не знайдено", "Brak wyników"],
    EscBack => ["Esc back", "Esc назад", "Esc wstecz"],
    RowOpen => ["Enter open", "Enter відкрити", "Enter otwórz"],
    RowCopy => ["Enter copy", "Enter копіювати", "Enter kopiuj"],
    RowSplit => ["Enter split screen", "Enter розділити екран", "Enter podziel ekran"],
    ValOn => ["on", "увімк.", "wł."],
    ValOff => ["off", "вимк.", "wył."],
    ValSet => ["set", "задано", "ustawiony"],
    ValNotSet => ["not set", "не задано", "nie ustawiono"],
    ValAuto => ["auto", "авто", "auto"],
    ValInUse => ["in use", "зайнято", "zajęte"],
    ValPressKeys => ["Press keys...", "Натисніть клавіші...", "Naciśnij klawisze..."],
    ValEnter => ["Enter", "Enter", "Enter"],

    // Mode titles
    TitleLaunch => ["Launch", "Запуск", "Uruchom"],
    TitleEssentials => ["Essentials", "Основне", "Podstawowe"],
    TitleInstall => ["Install apps", "Встановлення програм", "Instalacja aplikacji"],
    TitleUninstall => ["Uninstall", "Видалення програм", "Odinstalowywanie"],
    TitleSettings => ["Settings", "Налаштування", "Ustawienia"],
    TitlePower => ["Power", "Живлення", "Zasilanie"],
    TitlePowerTimer => ["Power timer", "Таймер живлення", "Minutnik zasilania"],
    TitleAi => ["AI chat", "Чат з ШІ", "Czat z AI"],
    TitleChats => ["AI chats", "Чати з ШІ", "Czaty z AI"],
    TitleHotkeys => ["Hotkeys", "Гарячі клавіші", "Skróty klawiszowe"],

    // Essentials menu
    LaunchApp => ["Launch app", "Запуск програм", "Uruchom aplikację"],
    AiChats => ["AI chats", "Чати з ШІ", "Czaty z AI"],
    InstallApps => ["Install apps", "Встановити програми", "Zainstaluj aplikacje"],
    UninstallApps => ["Uninstall", "Видалити програми", "Odinstaluj"],
    Settings => ["Settings", "Налаштування", "Ustawienia"],
    Power => ["Power", "Живлення", "Zasilanie"],

    // Footer hints
    HintLaunch => [
        "↑↓ move   Enter open   Tab essentials   Shift+Enter AI   Esc close",
        "↑↓ вибір   Enter відкрити   Tab меню   Shift+Enter ШІ   Esc закрити",
        "↑↓ ruch   Enter otwórz   Tab menu   Shift+Enter AI   Esc zamknij"
    ],
    HintEssentials => [
        "↑↓ move   1-6 select   Enter open   Alt+Esc quit   Esc close",
        "↑↓ вибір   1-6 обрати   Enter відкрити   Alt+Esc вийти   Esc закрити",
        "↑↓ ruch   1-6 wybór   Enter otwórz   Alt+Esc wyjdź   Esc zamknij"
    ],
    HintInstall => [
        "Type to search   ↑↓ move   Enter install/open   Esc back",
        "Пишіть для пошуку   ↑↓ вибір   Enter встановити   Esc назад",
        "Pisz, aby szukać   ↑↓ ruch   Enter instaluj   Esc wstecz"
    ],
    HintUninstall => [
        "Type to search   ↑↓ move   Enter uninstall   Esc back",
        "Пишіть для пошуку   ↑↓ вибір   Enter видалити   Esc назад",
        "Pisz, aby szukać   ↑↓ ruch   Enter odinstaluj   Esc wstecz"
    ],
    HintSettings => [
        "↑↓ move   1-9 edit/toggle   Enter edit/toggle   Esc back",
        "↑↓ вибір   1-9 змінити   Enter змінити   Esc назад",
        "↑↓ ruch   1-9 zmień   Enter zmień   Esc wstecz"
    ],
    HintPower => [
        "↑↓ move   1-7 run   Enter run   Esc back",
        "↑↓ вибір   1-7 виконати   Enter виконати   Esc назад",
        "↑↓ ruch   1-7 uruchom   Enter uruchom   Esc wstecz"
    ],
    HintTimerActive => [
        "Enter cancel timer   Esc back",
        "Enter скасувати таймер   Esc назад",
        "Enter anuluj minutnik   Esc wstecz"
    ],
    HintTimer => [
        "←→ field   ↑↓ adjust   Tab action   Enter start   Esc back",
        "←→ поле   ↑↓ змінити   Tab дія   Enter старт   Esc назад",
        "←→ pole   ↑↓ zmień   Tab akcja   Enter start   Esc wstecz"
    ],
    HintChats => [
        "Type to search   ↑↓ move   Enter open   Delete remove   Esc back",
        "Пишіть для пошуку   ↑↓ вибір   Enter відкрити   Delete видалити   Esc назад",
        "Pisz, aby szukać   ↑↓ ruch   Enter otwórz   Delete usuń   Esc wstecz"
    ],
    HintHotkeys => [
        "↑↓ move   1-6 change   Enter change   Delete reset   Esc back",
        "↑↓ вибір   1-6 змінити   Enter змінити   Delete скинути   Esc назад",
        "↑↓ ruch   1-6 zmień   Enter zmień   Delete resetuj   Esc wstecz"
    ],
    HintHotkeyCapture => [
        "Press the new shortcut   Esc cancel",
        "Натисніть нове сполучення   Esc скасувати",
        "Naciśnij nowy skrót   Esc anuluj"
    ],
    HintAi => [
        "Enter send   Ctrl+C copy answer   Ctrl+Shift+C copy chat   Esc back",
        "Enter надіслати   Ctrl+C копіювати відповідь   Ctrl+Shift+C весь чат   Esc назад",
        "Enter wyślij   Ctrl+C kopiuj odpowiedź   Ctrl+Shift+C cały czat   Esc wstecz"
    ],

    // Install / Uninstall
    InstallEmpty => [
        "No apps in config.json. Add winget ids or URLs there.",
        "У config.json немає програм. Додайте туди winget id або URL.",
        "Brak aplikacji w config.json. Dodaj tam identyfikatory winget lub adresy URL."
    ],

    // Settings rows
    SetApiKey => ["Gemini API key", "Ключ API Gemini", "Klucz API Gemini"],
    SetModel => ["Gemini model", "Модель Gemini", "Model Gemini"],
    SetLanguage => ["Language", "Мова", "Język"],
    SetThemeStyle => ["Theme style", "Стиль теми", "Styl motywu"],
    SetHotkeys => ["Hotkeys", "Гарячі клавіші", "Skróty klawiszowe"],
    SetAutorun => ["Start with Windows", "Запуск разом із Windows", "Uruchamiaj z systemem Windows"],
    SetReindex => ["Reindex apps", "Переіндексувати програми", "Zindeksuj aplikacje ponownie"],
    SetOpenConfig => ["Open config folder", "Відкрити теку конфігурації", "Otwórz folder konfiguracji"],
    SetOpenData => ["Open data folder", "Відкрити теку даних", "Otwórz folder danych"],

    // Power menu
    PwLock => ["Lock", "Заблокувати", "Zablokuj"],
    PwSleep => ["Sleep", "Сон", "Uśpij"],
    PwSignOut => ["Sign out", "Вийти з системи", "Wyloguj"],
    PwRestart => ["Restart", "Перезавантажити", "Uruchom ponownie"],
    PwShutDown => ["Shut down", "Вимкнути", "Wyłącz"],
    PwTimer => ["Timer...", "Таймер...", "Minutnik..."],
    PwConfirm => ["confirm", "підтвердити", "potwierdź"],

    // Power timer
    TimerRestartAfter => ["Restart after", "Перезавантаження через", "Restart za"],
    TimerShutdownAfter => ["Shut down after", "Вимкнення через", "Wyłączenie za"],
    TimerRestartIn => ["Restart in {}", "Перезавантаження через {}", "Restart za {}"],
    TimerShutdownIn => ["Shut down in {}", "Вимкнення через {}", "Wyłączenie za {}"],
    TimerHours => ["HOURS", "ГОДИНИ", "GODZINY"],
    TimerMinutes => ["MINUTES", "ХВИЛИНИ", "MINUTY"],
    TimerSeconds => ["SECONDS", "СЕКУНДИ", "SEKUNDY"],
    TimerNotScheduled => ["Not scheduled", "Не заплановано", "Nie zaplanowano"],
    TimerHintCancel => ["Enter cancels the timer", "Enter скасовує таймер", "Enter anuluje minutnik"],
    TimerHintSwitch => [
        "Tab switches between Restart and Shut down",
        "Tab перемикає між перезавантаженням і вимкненням",
        "Tab przełącza między restartem a wyłączeniem"
    ],

    // Status messages
    StSaved => ["Saved", "Збережено", "Zapisano"],
    StHotkeyInvalid => ["Use Ctrl/Alt/Win + a key", "Ctrl/Alt/Win + клавіша", "Ctrl/Alt/Win + klawisz"],
    StHotkeyDup => ["Already used by another action", "Уже використовується іншою дією", "Już używany przez inną akcję"],
    StConfirm => ["Press Enter again to confirm", "Натисніть Enter ще раз для підтвердження", "Naciśnij Enter ponownie, aby potwierdzić"],
    StSetTime => ["Set a time first", "Спочатку задайте час", "Najpierw ustaw czas"],
    StTimerCancelled => ["Timer cancelled", "Таймер скасовано", "Minutnik anulowany"],
    StTimerFinished => ["Timer finished", "Таймер завершено", "Minutnik zakończony"],
    StIndexed => ["Indexed {} apps", "Проіндексовано програм: {}", "Zindeksowano aplikacji: {}"],
    StReindexing => ["Reindexing...", "Індексація...", "Indeksowanie..."],
    StLoadingPackages => ["Loading winget packages...", "Завантаження пакетів winget...", "Ładowanie pakietów winget..."],
    StInvalidWinget => ["Invalid winget id; nothing was run.", "Неприпустимий ідентифікатор winget; нічого не запущено.", "Nieprawidłowy identyfikator winget; nic nie uruchomiono."],
    StInstalling => ["Installing {} in PowerShell...", "Встановлення {} у PowerShell...", "Instalowanie {} w PowerShell..."],
    StUninstalling => ["Uninstalling {} in PowerShell...", "Видалення {} у PowerShell...", "Odinstalowywanie {} w PowerShell..."],
    StNeedKey => ["Add a Gemini API key first", "Спочатку додайте ключ API Gemini", "Najpierw dodaj klucz API Gemini"],
    StThinking => ["Thinking...", "Думаю...", "Myślę..."],
    StCopied => ["Copied", "Скопійовано", "Skopiowano"],
    StChatCopied => ["Chat copied", "Чат скопійовано", "Czat skopiowany"],
    StChatDeleted => ["Chat deleted", "Чат видалено", "Czat usunięty"],
    StProviderSoon => [
        "This AI provider is not available yet",
        "Цей постачальник ШІ ще недоступний",
        "Ten dostawca AI nie jest jeszcze dostępny"
    ],

    // AI chats
    ChatsEmpty => [
        "No chats yet. Type a question in Launch and press Right Shift+Enter.",
        "Чатів ще немає. Введіть запитання в Запуску й натисніть правий Shift+Enter.",
        "Brak czatów. Wpisz pytanie w Uruchom i naciśnij prawy Shift+Enter."
    ],
    ChatMessages => ["Messages: {}", "Повідомлень: {}", "Wiadomości: {}"],
    AiYou => ["You", "Ви", "Ty"],
    BtnCopy => ["Copy", "Копіювати", "Kopiuj"],
}
