const SECTION_WIDTH: f64 = 192.0;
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
