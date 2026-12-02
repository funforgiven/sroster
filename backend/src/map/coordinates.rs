pub(crate) const SECTION_WIDTH: f64 = 192.0;
const X_ORIGIN: f64 = 135.0;
const Y_ORIGIN: f64 = 92.0;

pub(crate) fn coordinate(value: &str) -> Option<f64> {
    value.parse::<f64>().ok().filter(|value| value.abs() <= 1_000_000.0)
}

pub(crate) fn native_region(value: &str) -> Option<u16> {
    value.parse::<u16>().ok().or_else(|| value.parse::<i16>().ok().map(|region| region as u16))
}

pub(crate) fn section_position(rx: u8, ry: u8, x: f64, y: f64) -> (f64, f64) {
    ((f64::from(rx) - X_ORIGIN) * SECTION_WIDTH + x / 10.,
     (f64::from(ry) - Y_ORIGIN) * SECTION_WIDTH + y / 10.)
}

pub(crate) fn outdoor_region(x: f64, y: f64) -> Option<u16> {
    let row = (y / SECTION_WIDTH).floor() + Y_ORIGIN;
    let column = (x / SECTION_WIDTH).floor() + X_ORIGIN;
    if !(0.0..=127.0).contains(&row) || !(0.0..=255.0).contains(&column) {
        return None;
    }
    let region = (row as u16) << 8 | column as u16;
    (region != 0).then_some(region)
}

#[derive(PartialEq, Eq)]
pub(crate) struct MapArea {
    pub region: u16,
    outdoor: bool,
}

impl MapArea {
    pub fn new(region: u16, x: Option<f64>, y: Option<f64>) -> Self {
        let outdoor = x.zip(y).and_then(|(x, y)| outdoor_region(x, y)) == Some(region);
        Self { region, outdoor }
    }

    pub fn regions(&self) -> Vec<u16> {
        if !self.outdoor {
            return vec![self.region];
        }
        let row = self.region >> 8;
        let col = self.region & 255;
        (row.saturating_sub(1)..=(row + 1).min(127))
            .flat_map(|y| (col.saturating_sub(1)..=(col + 1).min(255)).map(move |x| (y << 8) | x))
            .filter(|&region| region > 0)
            .collect()
    }

    pub fn contains(&self, region: u16, x: f64, y: f64) -> bool {
        region == self.region
            || (self.outdoor
                && (region >> 8).abs_diff(self.region >> 8) <= 1
                && (region & 255).abs_diff(self.region & 255) <= 1
                && outdoor_region(x, y) == Some(region))
    }
}

/// The query binds the exact region at ?3 and the nearby region IDs at ?4.
/// Column expressions are internal SQL literals.
pub(crate) fn area_filter(region: &str, x: &str, y: &str) -> String {
    let left = format!("((({region}) & 255)-{X_ORIGIN})*{SECTION_WIDTH}");
    let bottom = format!("((({region}) >> 8)-{Y_ORIGIN})*{SECTION_WIDTH}");
    format!("({region}=?3 OR (({region}) IN (SELECT value FROM json_each(?4))
        AND ({x})>=({left}) AND ({x})<({left})+{SECTION_WIDTH}
        AND ({y})>=({bottom}) AND ({y})<({bottom})+{SECTION_WIDTH}))")
}
