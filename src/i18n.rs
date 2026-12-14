//! Français ou anglais. Chaque texte est écrit dans les deux langues, côte à
//! côte : `t!("Mes parties", "My matches")`, ou `tf!` pour un texte formaté.

use serde::{Deserialize, Serialize};
#[cfg(not(test))]
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Language {
    French,
    English,
}

impl Language {
    pub const ALL: [Language; 2] = [Language::French, Language::English];

    /// Le nom de la langue, dans cette langue.
    pub fn label(self) -> &'static str {
        match self {
            Language::French => "Français",
            Language::English => "English",
        }
    }

    /// Celle de Windows : français si Windows est en français, sinon anglais.
    pub fn system() -> Self {
        if crate::platform::system_is_french() {
            Language::French
        } else {
            Language::English
        }
    }
}

#[cfg(not(test))]
static ENGLISH: AtomicBool = AtomicBool::new(false);

// Les tests tournent en parallèle : chacun a sa langue (français par défaut).
#[cfg(test)]
thread_local! {
    static ENGLISH: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub fn set(lang: Language) {
    let on = lang == Language::English;
    #[cfg(not(test))]
    ENGLISH.store(on, Ordering::Relaxed);
    #[cfg(test)]
    ENGLISH.with(|e| e.set(on));
}

pub fn english() -> bool {
    #[cfg(not(test))]
    return ENGLISH.load(Ordering::Relaxed);
    #[cfg(test)]
    return ENGLISH.with(|e| e.get());
}

/// Texte fixe : `t!("français", "english")`.
#[macro_export]
macro_rules! t {
    ($fr:expr, $en:expr $(,)?) => {
        if $crate::i18n::english() { $en } else { $fr }
    };
}

/// Texte formaté : `tf!("{n} parties", "{n} matches")`, avec les mêmes
/// arguments pour les deux langues.
#[macro_export]
macro_rules! tf {
    ($fr:literal, $en:literal $(, $($arg:tt)*)?) => {
        if $crate::i18n::english() {
            format!($en $(, $($arg)*)?)
        } else {
            format!($fr $(, $($arg)*)?)
        }
    };
}

/// « s » au pluriel en français comme en anglais (1 partie, 2 parties ; 1 match… pas toujours :
/// pour les mots irréguliers, écrire les deux formes).
pub fn plural(n: impl Into<u64>) -> &'static str {
    if n.into() > 1 { "s" } else { "" }
}

/// « 1 partie », « 3 parties » ; « 1 match », « 3 matches ».
pub fn count_matches(n: u32) -> String {
    match (english(), n > 1) {
        (false, many) => format!("{n} partie{}", if many { "s" } else { "" }),
        (true, true) => format!("{n} matches"),
        (true, false) => format!("{n} match"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switches_language() {
        let n = 3;
        set(Language::French);
        assert_eq!(t!("Mes parties", "My matches"), "Mes parties");
        assert_eq!(tf!("{n} parties", "{n} matches"), "3 parties");
        assert_eq!(tf!("{} sur {}", "{} of {}", 1, 2), "1 sur 2");
        set(Language::English);
        assert_eq!(t!("Mes parties", "My matches"), "My matches");
        assert_eq!(tf!("{n} parties", "{n} matches"), "3 matches");
        set(Language::French);
        assert_eq!(plural(1u32), "");
        assert_eq!(plural(2u32), "s");
    }
}
