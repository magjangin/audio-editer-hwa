/// Rounds `sec` to `10^-digits` units first, then splits it, so a carry
/// (e.g. 4.99996s -> 5.0000s) reaches the seconds/minutes fields.
fn rounded_units(sec: f32, digits: u32) -> (u64, u64) {
    if !sec.is_finite() {
        return (0, 0);
    }
    let scale = 10u64.pow(digits);
    let units = (sec.max(0.0) as f64 * scale as f64).round() as u64;
    (units / scale, units % scale)
}

pub fn format_timestamp(sec: f32) -> String {
    let (whole, frac) = rounded_units(sec, 2);
    format!("{:02}:{:02}.{:02}", whole / 60, whole % 60, frac)
}

pub fn format_ms_timestamp(sec: f32) -> String {
    let (whole, frac) = rounded_units(sec, 4);
    format!("{:02}:{:02}.{:04}", whole / 60, whole % 60, frac)
}

pub fn format_precise_timestamp(sec: f32) -> String {
    let (whole, frac) = rounded_units(sec, 4);
    format!("{:02}:{:02}:{:02}.{:04}", whole / 3600, (whole % 3600) / 60, whole % 60, frac)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn carries_into_seconds_and_minutes() {
        assert_eq!(format_precise_timestamp(4.99996), "00:00:05.0000");
        assert_eq!(format_precise_timestamp(3599.99996), "01:00:00.0000");
        assert_eq!(format_ms_timestamp(59.99996), "01:00.0000");
        assert_eq!(format_timestamp(59.996), "01:00.00");
    }

    #[test]
    fn keeps_four_decimals() {
        assert_eq!(format_precise_timestamp(4.1214), "00:00:04.1214");
        assert_eq!(format_ms_timestamp(4.125), "00:04.1250");
        assert_eq!(format_timestamp(0.0), "00:00.00");
        assert_eq!(format_precise_timestamp(f32::NAN), "00:00:00.0000");
        assert_eq!(format_precise_timestamp(f32::INFINITY), "00:00:00.0000");
    }
}
