use crate::model::Settings;
use chrono::{NaiveDate, NaiveTime};

pub fn time(time: NaiveTime, settings: &Settings) -> String {
    time.format(match (settings.clock_24h, settings.clock_seconds) {
        (true, false) => "%H:%M",
        (true, true) => "%H:%M:%S",
        (false, false) => "%-I:%M %p",
        (false, true) => "%-I:%M:%S %p",
    })
    .to_string()
}

pub fn date(date: NaiveDate) -> String {
    date.format("%a, %d %b").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn twelve_hour_clock_handles_midnight_noon_and_seconds() {
        let mut settings = Settings::default();
        settings.clock_24h = false;
        assert_eq!(
            time(NaiveTime::from_hms_opt(0, 5, 9).unwrap(), &settings),
            "12:05 AM"
        );
        assert_eq!(
            time(NaiveTime::from_hms_opt(12, 0, 0).unwrap(), &settings),
            "12:00 PM"
        );
        settings.clock_seconds = true;
        assert_eq!(
            time(NaiveTime::from_hms_opt(23, 5, 9).unwrap(), &settings),
            "11:05:09 PM"
        );
    }

    #[test]
    fn twenty_four_hour_clock_preserves_zero_padding() {
        let mut settings = Settings::default();
        assert_eq!(
            time(NaiveTime::from_hms_opt(0, 5, 9).unwrap(), &settings),
            "00:05"
        );
        settings.clock_seconds = true;
        assert_eq!(
            time(NaiveTime::from_hms_opt(0, 5, 9).unwrap(), &settings),
            "00:05:09"
        );
    }
}
