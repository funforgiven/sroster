pub(crate) const TRSRO_LOCALE: i64 = 56;

pub(crate) fn search_locale(game_locale: Option<i64>) -> Option<&'static str> {
    (game_locale == Some(TRSRO_LOCALE)).then_some("tr")
}

pub(crate) fn lower_label(label: &str, turkish: bool) -> String {
    if turkish && label.contains(['I', 'İ']) {
        // Keep the two Turkish case pairs, including a decomposed capital dotted I.
        label.replace("I\u{0307}", "i").replace('I', "ı").replace('İ', "i").to_lowercase()
    } else {
        label.to_lowercase()
    }
}

pub(crate) struct Search {
    label_term: String,
    code_term: String,
    turkish: bool,
}

impl Search {
    pub(crate) fn new(term: &str, game_locale: Option<i64>) -> Self {
        let turkish = search_locale(game_locale).is_some();
        Self { label_term: lower_label(term, turkish), code_term: term.to_lowercase(), turkish }
    }

    pub(crate) fn matches(&self, label: Option<&str>, code: Option<&str>) -> bool {
        self.code_term.is_empty()
            || label.is_some_and(|label| lower_label(label, self.turkish).contains(&self.label_term))
            || code.is_some_and(|code| code.to_lowercase().contains(&self.code_term))
    }
}
