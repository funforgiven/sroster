use serde::{Deserialize, Serialize};
use rusqlite::{Connection, OptionalExtension};

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Locale {
    En,
    Tr,
    De,
    Es,
    #[serde(rename = "pt-BR")]
    PtBr,
}

impl Locale {
    pub(crate) fn for_player(db: &Connection, player: i64) -> rusqlite::Result<Self> {
        let tag: Option<String> = db.query_row(
            "SELECT locale FROM appearance_preferences WHERE player=?1",
            [player], |row| row.get(0),
        ).optional()?.flatten();
        Ok(tag.as_deref().and_then(Self::parse).unwrap_or(Self::En))
    }

    pub(crate) fn parse(tag: &str) -> Option<Self> {
        let language = tag.trim().split('-').next()?.to_ascii_lowercase();
        match language.as_str() {
            "en" => Some(Self::En),
            "tr" => Some(Self::Tr),
            "de" => Some(Self::De),
            "es" => Some(Self::Es),
            "pt" => Some(Self::PtBr),
            _ => None,
        }
    }

    pub(crate) fn tag(self) -> &'static str {
        match self {
            Self::En => "en",
            Self::Tr => "tr",
            Self::De => "de",
            Self::Es => "es",
            Self::PtBr => "pt-BR",
        }
    }

    pub(crate) fn text(self, messages: [&'static str; 5]) -> &'static str {
        messages[match self {
            Self::En => 0,
            Self::Tr => 1,
            Self::De => 2,
            Self::Es => 3,
            Self::PtBr => 4,
        }]
    }

    pub(crate) fn grouped_integer(self, number: i64) -> String {
        let digits = self.grouped_unsigned(u128::from(number.unsigned_abs()));
        if number < 0 {
            format!("-{digits}")
        } else {
            digits
        }
    }

    pub(crate) fn grouped_unsigned(self, number: u128) -> String {
        let digits = number.to_string();
        if self == Self::Es && digits.len() == 4 {
            return digits;
        }
        let separator = if self == Self::En { ',' } else { '.' };
        let mut text = String::with_capacity(digits.len() + digits.len() / 3);
        for (position, digit) in digits.bytes().enumerate() {
            if position > 0 && (digits.len() - position) % 3 == 0 {
                text.push(separator);
            }
            text.push(char::from(digit));
        }
        text
    }

    pub(crate) fn whole_percent(self, number: u8) -> String {
        match self {
            Self::Tr => format!("%{number}"),
            Self::De | Self::Es => format!("{number}\u{00a0}%"),
            Self::En | Self::PtBr => format!("{number}%"),
        }
    }
}
