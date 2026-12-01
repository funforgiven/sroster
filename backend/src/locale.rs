use serde::{Deserialize, Serialize};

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
}
