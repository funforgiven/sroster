use super::{Item, Theme, labels::{base_stats, equipment_stat, item_gender, item_race, labels, stat_rolls, stat_values}};
use crate::{db::{ApiError, Result}, locale::Locale};
use axum::http::StatusCode;
use resvg::{tiny_skia, usvg};
use std::sync::{Arc, OnceLock};

pub(super) fn unavailable() -> ApiError {
    ApiError(
        StatusCode::INTERNAL_SERVER_ERROR,
        "Item picture unavailable.",
    )
}

fn fonts() -> Arc<usvg::fontdb::Database> {
    static DB: OnceLock<Arc<usvg::fontdb::Database>> = OnceLock::new();
    DB.get_or_init(|| {
        let mut db = usvg::fontdb::Database::new();
        db.load_font_data(include_bytes!("../../assets/fonts/Roboto-Regular.ttf").to_vec());
        db.load_system_fonts();
        db.set_sans_serif_family("Roboto");
        Arc::new(db)
    })
    .clone()
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn stat_number(value: f64, locale: Locale) -> String {
    let scaled = (value * 10_000.0).round() as u64;
    let whole = locale.grouped_unsigned(u128::from(scaled / 10_000));
    let fraction = scaled % 10_000;
    if fraction == 0 {
        return whole;
    }
    let separator = if locale == Locale::En { '.' } else { ',' };
    let decimals = format!("{fraction:04}");
    format!("{whole}{separator}{}", decimals.trim_end_matches('0'))
}

fn stat_range(stat: crate::items::EquipmentStat, [low, high]: [f64; 2], locale: Locale) -> String {
    let mut value = stat_number(low, locale);
    if low != high {
        value.push_str(&format!("–{}", stat_number(high, locale)));
    }
    value.push_str(stat.unit());
    value
}

fn unit_from_stack(total: u128, quantity: u128, locale: Locale) -> String {
    let whole = total / quantity;
    let rest = total % quantity;
    if rest == 0 {
        return locale.grouped_unsigned(whole);
    }
    let (mut divisor, mut remainder) = (quantity, rest);
    while remainder != 0 {
        (divisor, remainder) = (remainder, divisor % remainder);
    }
    let fraction = format!("{}/{}", locale.grouped_unsigned(rest / divisor), locale.grouped_unsigned(quantity / divisor));
    if whole == 0 { fraction } else { format!("{} + {fraction}", locale.grouped_unsigned(whole)) }
}

// Long unbroken names occur in untranslated game data, too.
fn lines(text: &str, limit: usize) -> Vec<String> {
    let mut result = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        if !line.is_empty() {
            if line.chars().count() + 1 + word.chars().count() > limit {
                result.push(std::mem::take(&mut line));
            } else {
                line.push(' ');
            }
        }
        for ch in word.chars() {
            if line.chars().count() == limit {
                result.push(std::mem::take(&mut line));
            }
            line.push(ch);
        }
    }
    if !line.is_empty() {
        result.push(line);
    }
    result
}

fn svg(item: &Item, character: Option<&str>, theme: Theme, locale: Locale, has_icon: bool) -> (String, u32) {
    let text = labels(locale);
    let (bg, panel, ink, muted, rule, accent, gold) = match theme {
        Theme::Dark => (
            "#101a1e", "#19262c", "#f2f1e9", "#b9c8c6", "#36464a", "#91d3bd", "#f0c475",
        ),
        Theme::Light => (
            "#f3f0e6", "#fffdf7", "#202f32", "#485e5d", "#d8ded4", "#216650", "#7e4f13",
        ),
    };
    let mut body = String::new();
    let mut y = 110;
    let (title_x, line_length) = if has_icon {
        body.push_str(&format!(r#"<rect x="42" y="82" width="66" height="66" rx="8" fill="{bg}" stroke="{rule}"/>"#));
        (126, 17)
    } else {
        (42, 21)
    };
    let rarity = item.facts.as_ref().and_then(|facts| facts.rare);
    let title_color = if rarity == Some(true) || item.rare == Some(true) { gold } else { ink };
    let name = if item.name_known == Some(false) { text.unknown_item } else { &item.name };
    for line in lines(name, line_length) {
        body.push_str(&format!(
            r#"<text x="{title_x}" y="{y}" fill="{title_color}" font-size="32">{}</text>"#,
            escape(&line)
        ));
        y += 40;
    }
    y += 12;
    if has_icon {
        y = y.max(184);
    }
    let number = |value: u64| locale.grouped_unsigned(u128::from(value));
    let quantity = item.quantity.filter(|&quantity| quantity > 0).map(u128::from);
    let total = item.total_gold.as_deref().and_then(|value| value.parse::<u128>().ok());
    let per_item = item.unit_gold.map(number).or_else(|| Some(unit_from_stack(total?, quantity?, locale)));
    let stack_gold = total.or_else(|| Some(u128::from(item.unit_gold?) * quantity?));
    let rarity_value = |is_rare| if is_rare { text.rare } else { text.standard }.to_owned();
    let model_rarity = item.facts.as_ref().and_then(|facts| facts.seal_grade.clone())
        .or_else(|| rarity.map(rarity_value));
    let requirements = item.facts.as_ref().and_then(|facts| facts.requirements.as_ref());
    let has_required_level = requirements.is_some_and(|values| values.level.is_some() || !values.masteries.is_empty());
    let stats = [
        (text.kind, item.category.as_deref().map(|value| text.category(value).to_owned())),
        (text.model, item.model.map(|value| value.to_string())),
        (text.quantity, item.quantity.map(number)),
        (text.enhancement, item.plus.map(|value| format!("+{value}"))),
        (text.durability, item.durability.map(number)),
        (text.degree, item.facts.as_ref().and_then(|facts| facts.degree).map(|value| number(u64::from(value)))),
        (text.race, requirements.and_then(|values| values.race).map(|value| item_race(value, locale).to_owned())),
        (text.gender, requirements.and_then(|values| values.gender).map(|value| item_gender(value, locale).to_owned())),
        (text.required_level, requirements.and_then(|values| values.level).map(|value| number(u64::from(value)))),
        (text.item_level, item.facts.as_ref().and_then(|facts| facts.level)
            .filter(|_| !has_required_level).map(|value| value.to_string())),
        (text.max_stack, item.facts.as_ref().and_then(|facts| facts.max_stack).map(|value| number(u64::from(value.get())))),
        (text.cash_item, item.facts.as_ref().and_then(|facts| facts.cash_item)
            .map(|value| if value { text.yes } else { text.no }.to_owned())),
        (text.rarity, model_rarity),
        (text.blue_options, item.blue_options.map(|value| number(u64::from(value)))),
        (text.gold_per_item, per_item),
        (text.total_gold, stack_gold.map(|value| locale.grouped_unsigned(value))),
        (text.drop, item.rare.map(rarity_value)),
    ];
    let mastery_rows = requirements.into_iter().flat_map(|values| &values.masteries).map(|mastery| {
        (text.required_mastery, Some(format!("{} · {}", mastery.name, number(u64::from(mastery.level)))))
    });
    for (label, value) in stats.into_iter().chain(mastery_rows) {
        if let Some(value) = value {
            let rows = if label == text.required_mastery { lines(&value, 31) } else { vec![value] };
            body.push_str(&format!(r#"<path d="M42 {} H678" stroke="{rule}"/><text x="42" y="{y}" fill="{muted}">{}</text>"#,
                y - 27, escape(label)));
            for row in rows {
                body.push_str(&format!(r#"<text x="678" y="{y}" text-anchor="end" fill="{ink}">{}</text>"#, escape(&row)));
                y += 43;
            }
        }
    }
    if let Some(facts) = item.facts.as_ref().filter(|facts| facts.base_stats.keys().any(|stat| !item.stat_values.contains_key(stat))) {
        body.push_str(&format!(r#"<text x="42" y="{y}" fill="{accent}">{}</text>"#, escape(base_stats(locale))));
        y += 34;
        for (&stat, &bounds) in facts.base_stats.iter().filter(|(stat, _)| !item.stat_values.contains_key(*stat)) {
            let value = stat_range(stat, bounds, locale);
            body.push_str(&format!(r#"<path d="M42 {} H678" stroke="{rule}"/><text x="42" y="{y}" fill="{muted}">{}</text><text x="678" y="{y}" text-anchor="end" fill="{ink}">{}</text>"#,
                y - 25, escape(equipment_stat(stat, locale)), escape(&value)));
            y += 34;
        }
    }
    if !item.stat_rolls.is_empty() {
        let heading = if item.stat_values.is_empty() { stat_rolls(locale) } else { stat_values(locale) };
        body.push_str(&format!(r#"<text x="42" y="{y}" fill="{accent}">{}</text>"#, escape(heading)));
        y += 34;
        for (&stat, &roll) in &item.stat_rolls {
            let percent = locale.whole_percent(roll);
            let value = match item.stat_values.get(&stat) {
                Some(&bounds) => format!("{} (+{percent})", stat_range(stat, bounds, locale)),
                None => percent,
            };
            body.push_str(&format!(r#"<path d="M42 {} H678" stroke="{rule}"/><text x="42" y="{y}" fill="{muted}">{}</text><text x="678" y="{y}" text-anchor="end" fill="{ink}">{}</text>"#,
                y - 25, escape(equipment_stat(stat, locale)), escape(&value)));
            y += 34;
        }
    }
    for attribute in &item.blue_attributes {
        for line in lines(&attribute.label, 46) {
            body.push_str(&format!(r#"<text x="42" y="{y}" fill="{ink}">{}</text>"#, escape(&line)));
            y += 28;
        }
    }
    if let Some(name) = character {
        body.push_str(&format!(
            r#"<text x="42" y="{y}" fill="{muted}" font-size="17">{}</text>"#, escape(text.character)
        ));
        y += 28;
        for line in lines(name, 29) {
            body.push_str(&format!(
                r#"<text x="42" y="{y}" fill="{ink}" font-size="21">{}</text>"#,
                escape(&line)
            ));
            y += 28;
        }
    }
    let height = (y + 20) as u32;
    let panel_height = height - 20;
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="720" height="{height}">
      <rect width="720" height="{height}" fill="{bg}"/>
      <rect x="10" y="10" width="700" height="{panel_height}" rx="12" fill="{panel}" stroke="{rule}"/>
      <g font-family="Roboto, sans-serif" font-size="21">
        <text x="42" y="56" fill="{accent}" font-size="19" letter-spacing="2">SROSTER</text>
        <text x="678" y="56" text-anchor="end" fill="{muted}" font-size="16">Silkroad Online</text>
        {body}
      </g></svg>"#
    );
    (svg, height)
}

pub(super) fn png(
    item: &Item, character: Option<&str>, theme: Theme, locale: Locale, icon: Option<&[u8]>,
) -> Result<Vec<u8>> {
    let icon = icon.and_then(|bytes| tiny_skia::Pixmap::decode_png(bytes).ok());
    let (svg, height) = svg(item, character, theme, locale, icon.is_some());
    let options = usvg::Options {
        fontdb: fonts(),
        font_family: "Roboto".to_owned(),
        ..Default::default()
    };
    let tree = usvg::Tree::from_str(&svg, &options).map_err(|_| unavailable())?;
    let mut image = tiny_skia::Pixmap::new(720, height).ok_or_else(unavailable)?;
    resvg::render(&tree, tiny_skia::Transform::identity(), &mut image.as_mut());
    if let Some(icon) = icon {
        let scale = 56.0 / icon.width().max(icon.height()) as f32;
        let x = 75.0 - icon.width() as f32 * scale / 2.0;
        let y = 115.0 - icon.height() as f32 * scale / 2.0;
        let transform = tiny_skia::Transform::from_row(scale, 0.0, 0.0, scale, x, y);
        image.draw_pixmap(0, 0, icon.as_ref(), &tiny_skia::PixmapPaint::default(), transform, None);
    }
    image.encode_png().map_err(|_| unavailable())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn localizes_app_owned_labels_and_counts_without_changing_native_names_or_ids() {
        let mut item: Item = serde_json::from_str(r#"{
            "name":"Ébène & Jade", "model":12345, "quantity":12345, "plus":7, "category":"weapons",
            "facts":{"cash_item":false}, "rare":true
        }"#).unwrap();
        let (picture, _) = svg(&item, Some("Çağ & Kılıç"), Theme::Dark, Locale::Tr, false);
        for text in ["Miktar", "12.345", "12345", "Silahlar", "Hayır", "Nadir", "Ébène &amp; Jade", "Çağ &amp; Kılıç", "+7"] {
            assert!(picture.contains(text), "Expected {text}");
        }
        item.name_known = Some(false);
        let (picture, _) = svg(&item, None, Theme::Light, Locale::Tr, false);
        assert!(picture.contains("Bilinmeyen eşya"));
        assert!(!picture.contains("Ébène"));
        assert_eq!(Locale::Es.grouped_unsigned(1_234), "1234");
        assert_eq!(Locale::Es.grouped_unsigned(12_345), "12.345");
        assert_eq!(Locale::En.grouped_unsigned(0), "0");
    }

    #[test]
    fn renders_explicit_equipment_requirements_with_native_mastery_names() {
        let item: Item = serde_json::from_str(r#"{
            "name":"Native armor","model":512,"facts":{"level":111,"degree":12,"requirements":{
                "race":"european","gender":"female","masteries":[{"id":518,"name":"Cleric & A","level":111}]}}
        }"#).unwrap();
        let (picture, _) = svg(&item, None, Theme::Light, Locale::PtBr, false);
        for expected in [">Grau</text>", ">12</text>", ">Raça</text>", ">Europeia</text>",
            ">Gênero</text>", ">Feminino</text>", ">Maestria exigida</text>", ">Cleric &amp; A · 111</text>"] {
            assert!(picture.contains(expected), "Expected {expected}");
        }
        assert!(!picture.contains("Nível do item"));
    }

    #[test]
    fn renders_model_rarity_and_drop_classification_independently() {
        let item: Item = serde_json::from_str(r#"{
            "name":"Mirage Bow", "model":4188, "facts":{"rare":true}, "rare":false
        }"#).unwrap();
        let (picture, _) = svg(&item, None, Theme::Dark, Locale::En, false);
        for text in [r##"fill="#f0c475" font-size="32">Mirage Bow"##, ">Rarity</text>",
                     ">Rare</text>", ">Drop</text>", ">Standard</text>"] {
            assert!(picture.contains(text), "Expected {text}");
        }
        let item: Item = serde_json::from_str(r#"{"name":"Potion","facts":{"rare":1}}"#).unwrap();
        let (picture, _) = svg(&item, None, Theme::Light, Locale::En, false);
        assert!(!picture.contains(">Rarity</text>"));
    }

    #[test]
    fn pictures_show_the_seal_when_the_model_has_confirmed_rarity() {
        let item: Item = serde_json::from_str(r#"{"name":"Dragon Blade","facts":{"rare":true,"seal_grade":"Legend & Special"}}"#).unwrap();
        let (picture, _) = svg(&item, None, Theme::Dark, Locale::En, false);
        assert!(picture.contains(">Legend &amp; Special</text>"));
        for raw in [
            r#"{"name":"Blade","facts":{"rare":false,"seal_grade":"Wrong seal"}}"#,
            r#"{"name":"Blade","rare":true,"facts":{"seal_grade":"Wrong seal"}}"#,
        ] {
            let item: Item = serde_json::from_str(raw).unwrap();
            let (picture, _) = svg(&item, None, Theme::Light, Locale::En, false);
            assert!(!picture.contains("Wrong seal"));
        }
    }

    #[test]
    fn shows_known_drop_option_counts_including_zero() {
        let mut item: Item = serde_json::from_str(r#"{"name":"Mirage Bow","blue_options":0}"#).unwrap();
        let (picture, _) = svg(&item, None, Theme::Dark, Locale::Tr, false);
        assert!(picture.contains(">Mavi özellikler</text>"));
        assert!(picture.contains(">0</text>"));
        item.blue_options = None;
        let (picture, _) = svg(&item, None, Theme::Dark, Locale::Tr, false);
        assert!(!picture.contains(">Mavi özellikler</text>"));
    }

    #[test]
    fn displays_native_option_labels_as_text() {
        let item: Item = serde_json::from_str(r#"{"name":"Mirage Bow","blue_options":1,
            "blue_attributes":[{"id":11,"label":"Str 5 & Stamina"}]}"#).unwrap();
        let (picture, _) = svg(&item, None, Theme::Light, Locale::Tr, false);
        assert!(picture.contains("Str 5 &amp; Stamina"));
    }

    #[test]
    fn base_ranges_render_separately_from_current_durability() {
        let item: Item = serde_json::from_str(r#"{"name":"Guard","durability":27,
            "facts":{"base_stats":{"durability_capacity":[46,56],"physical_reinforcement":[4.2,5.2],
                       "magical_defense":[-0.0,4]}}}"#).unwrap();
        let (picture, _) = svg(&item, None, Theme::Dark, Locale::Tr, false);
        for content in ["Temel ekipman değerleri", "Azami dayanıklılık", ">27</text>", "46–56", "4,2–5,2 %", "0–4"] {
            assert!(picture.contains(content), "Expected {content}");
        }
    }

    #[test]
    fn shows_zero_and_full_rolls_as_percentages_separately_from_base_ranges() {
        let item: Item = serde_json::from_str(r#"{"name":"Mirage Bow","stat_rolls":{"attack_rate":0,"critical":100},
            "facts":{"base_stats":{"critical":[6,12]}}}"#).unwrap();
        let (picture, _) = svg(&item, None, Theme::Light, Locale::En, false);
        for value in ["Base equipment stats", "Rolled stat percentages", ">6–12</text>", ">0%</text>", ">100%</text>"] {
            assert!(picture.contains(value), "Expected {value}");
        }
    }

    #[test]
    fn renders_qualified_values_with_their_roll_and_keeps_other_base_ranges() {
        let item: Item = serde_json::from_str(r#"{"name":"Mirage Bow","stat_rolls":{"physical_attack":51,"critical":100},
            "stat_values":{"physical_attack":[156,256]},
            "facts":{"base_stats":{"physical_attack":[100,231],"critical":[3,15]}}}"#).unwrap();
        let (picture, _) = svg(&item, None, Theme::Light, Locale::En, false);
        for value in ["Equipment stats", ">156–256 (+51%)</text>", ">100%</text>", ">3–15</text>"] {
            assert!(picture.contains(value), "Expected {value}");
        }
        assert!(!picture.contains(">100–231</text>"));
    }

    #[test]
    fn renders_gold_quotes_with_the_same_exact_values_as_the_item_card() {
        for (quote, locale, expected) in [
            (r#""quantity":3,"total_gold":"101""#, Locale::En, ["33 + 2/3", "101"]),
            (r#""quantity":4,"total_gold":"2""#, Locale::Tr, ["1/2", "2"]),
            (r#""quantity":6,"total_gold":"12345""#, Locale::De, ["2.057 + 1/2", "12.345"]),
            (r#""quantity":6,"total_gold":"12345""#, Locale::Es, ["2057 + 1/2", "12.345"]),
            (r#""quantity":1,"total_gold":"9007199254740993""#, Locale::PtBr, ["9.007.199.254.740.993", "9.007.199.254.740.993"]),
            (r#""quantity":10000,"unit_gold":9007199254740991"#, Locale::En, ["9,007,199,254,740,991", "90,071,992,547,409,910,000"]),
            (r#""quantity":7,"total_gold":"0""#, Locale::En, ["0", "0"]),
        ] {
            let item: Item = serde_json::from_str(&format!(r#"{{"name":"Stall stack",{quote}}}"#)).unwrap();
            for theme in [Theme::Dark, Theme::Light] {
                let (picture, _) = svg(&item, None, theme, locale, false);
                let text = labels(locale);
                for (caption, value) in [text.gold_per_item, text.total_gold].into_iter().zip(expected) {
                    let caption_end = format!(">{caption}</text>");
                    let (_, row) = picture.split_once(caption_end.as_str()).unwrap();
                    let (displayed, _) = row.split_once("</text>").unwrap();
                    assert_eq!(displayed.rsplit_once('>').unwrap().1, value, "{caption}");
                }
            }
        }

        let item: Item = serde_json::from_str(r#"{"name":"Unpriced item","quantity":4}"#).unwrap();
        let (picture, _) = svg(&item, None, Theme::Dark, Locale::En, false);
        assert!(!picture.contains("Gold per item"));
        assert!(!picture.contains("Total gold"));
    }

    #[test]
    fn applies_each_locale_percent_pattern_to_fixed_values_and_rolls() {
        let item: Item = serde_json::from_str(r#"{"name":"Mirage Bow","stat_rolls":{"critical":100,"attack_rate":0},
            "stat_values":{"critical":[15,15]}}"#).unwrap();
        for (locale, zero, full) in [
            (Locale::En, "0%", "100%"), (Locale::Tr, "%0", "%100"), (Locale::De, "0\u{00a0}%", "100\u{00a0}%"),
            (Locale::Es, "0\u{00a0}%", "100\u{00a0}%"), (Locale::PtBr, "0%", "100%"),
        ] {
            let (picture, _) = svg(&item, None, Theme::Light, locale, false);
            assert!(picture.contains(format!(">{zero}</text>").as_str()));
            assert!(picture.contains(format!(">15 (+{full})</text>").as_str()));
        }
    }
}
