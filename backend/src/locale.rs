use axum::{
    Json,
    http::{HeaderMap, HeaderValue, header},
    response::{IntoResponse, Response},
};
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

pub(crate) fn requested_locale(headers: &HeaderMap, explicit: Option<&str>) -> Locale {
    if let Some(tag) = explicit {
        return Locale::parse(tag).unwrap_or(Locale::En);
    }
    let mut best = (Locale::En, 0.0);
    for language in headers.get_all(header::ACCEPT_LANGUAGE).iter()
        .filter_map(|value| value.to_str().ok()).flat_map(|value| value.split(','))
    {
        let (tag, qualifier) = language.split_once(';').unwrap_or((language, "q=1"));
        let Some(locale) = Locale::parse(tag) else { continue };
        let weight = qualifier.trim().strip_prefix("q=").and_then(|q| q.trim().parse::<f32>().ok());
        if let Some(weight) = weight.filter(|weight| *weight > best.1 && *weight <= 1.0) {
            best = (locale, weight);
        }
    }
    best.0
}

pub(crate) fn localized_json(locale: Locale, data: impl Serialize) -> Response {
    let mut response = Json(data).into_response();
    response.headers_mut().insert(header::CONTENT_LANGUAGE, HeaderValue::from_static(locale.tag()));
    response.headers_mut().insert(header::VARY, HeaderValue::from_static("Accept-Language"));
    response
}
