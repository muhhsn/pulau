//! Greeting shown once when Pulau starts: "Selamat pagi/siang/sore/malam" by the system clock.

/// Period word by hour: 04-10 pagi, 11-14 siang, 15-17 sore, 18-03 malam.
pub fn period_for_hour(h: u32) -> &'static str {
    match h {
        4..=10 => "pagi",
        11..=14 => "siang",
        15..=17 => "sore",
        _ => "malam",
    }
}

/// The words shown one by one at startup: "Hello", "Selamat", then the period of the day.
pub fn words_for_hour(h: u32) -> Vec<String> {
    vec!["Hello".into(), "Selamat".into(), period_for_hour(h).into()]
}

/// The words for the current local time.
pub fn now() -> Vec<String> {
    let h = gtk4::glib::DateTime::now_local().map(|d| d.hour() as u32).unwrap_or(12);
    words_for_hour(h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn periods_cover_the_day() {
        for (h, p) in [(4, "pagi"), (10, "pagi"), (11, "siang"), (14, "siang"), (15, "sore"), (17, "sore"), (18, "malam"), (0, "malam"), (3, "malam")] {
            assert_eq!(period_for_hour(h), p, "hour {h}");
        }
    }

    #[test]
    fn words_start_with_hello_then_selamat() {
        assert_eq!(words_for_hour(8), vec!["Hello", "Selamat", "pagi"]);
    }
}
