use super::{Item, Theme};
use crate::db::{ApiError, Result};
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

pub(super) fn png(item: &Item, character: Option<&str>, theme: Theme) -> Result<Vec<u8>> {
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
    let title_color = if item.rare == Some(true) { gold } else { ink };
    for line in lines(&item.name, 21) {
        body.push_str(&format!(
            r#"<text x="42" y="{y}" fill="{title_color}" font-size="32">{}</text>"#,
            escape(&line)
        ));
        y += 40;
    }
    y += 12;
    let stats = [
        ("Type", item.category.clone()),
        ("Model", item.model.map(|v| v.to_string())),
        ("Quantity", item.quantity.map(|v| v.to_string())),
        ("Enhancement", item.plus.map(|v| format!("+{v}"))),
        ("Durability", item.durability.map(|v| v.to_string())),
        ("Item level", item.facts.as_ref().and_then(|facts| facts.level).map(|v| v.to_string())),
        ("Max stack", item.facts.as_ref().and_then(|facts| facts.max_stack).map(|v| v.to_string())),
        ("Cash item", item.facts.as_ref().and_then(|facts| facts.cash_item).map(|v| if v { "Yes" } else { "No" }.into())),
        ("Gold per item", item.unit_gold.map(|v| v.to_string())),
        (
            "Drop",
            item.rare
                .map(|v| if v { "Rare" } else { "Standard" }.into()),
        ),
    ];
    for (label, value) in stats {
        if let Some(value) = value {
            body.push_str(&format!(r#"<path d="M42 {} H678" stroke="{rule}"/><text x="42" y="{y}" fill="{muted}">{label}</text><text x="678" y="{y}" text-anchor="end" fill="{ink}">{}</text>"#,y-27,escape(&value)));
            y += 43;
        }
    }
    if let Some(name) = character {
        body.push_str(&format!(
            r#"<text x="42" y="{y}" fill="{muted}" font-size="17">Character</text>"#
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
    let height = y + 20;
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
    let options = usvg::Options {
        fontdb: fonts(),
        font_family: "Roboto".to_owned(),
        ..Default::default()
    };
    let tree = usvg::Tree::from_str(&svg, &options).map_err(|_| unavailable())?;
    let mut image = tiny_skia::Pixmap::new(720, height as u32).ok_or_else(unavailable)?;
    resvg::render(&tree, tiny_skia::Transform::identity(), &mut image.as_mut());
    image.encode_png().map_err(|_| unavailable())
}
