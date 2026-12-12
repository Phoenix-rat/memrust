//! Sayı, boyut ve zaman biçimleri (İngilizce ve Türkçe yazım kurallarıyla).

use crate::i18n;

const KB: f64 = 1024.0;
const MB: f64 = KB * 1024.0;
const GB: f64 = MB * 1024.0;

/// Tek basamaklı ondalık; ",0"/".0" atılır. Türkçede ayırıcı virgül.
fn decimal(value: f64, turkish: bool) -> String {
    let rounded = (value * 10.0).round() / 10.0;
    if rounded.fract() == 0.0 {
        format!("{rounded:.0}")
    } else if turkish {
        format!("{rounded:.1}").replace('.', ",")
    } else {
        format!("{rounded:.1}")
    }
}

/// 1024 tabanlı, Windows'un gösterdiği gibi "GB" etiketiyle.
pub fn bytes(value: u64) -> String {
    bytes_in(value, i18n::turkish())
}

fn bytes_in(value: u64, turkish: bool) -> String {
    let v = value as f64;
    if v >= 100.0 * GB {
        format!("{:.0} GB", v / GB)
    } else if v >= GB {
        format!("{} GB", decimal(v / GB, turkish))
    } else if v >= MB {
        format!("{:.0} MB", v / MB)
    } else if v >= KB {
        format!("{:.0} KB", v / KB)
    } else {
        format!("{value} B")
    }
}

/// İngilizce "62%", Türkçe "%62".
pub fn percent(value: f32) -> String {
    percent_in(value, i18n::turkish())
}

fn percent_in(value: f32, turkish: bool) -> String {
    let v = value.clamp(0.0, 100.0);
    if turkish { format!("%{v:.0}") } else { format!("{v:.0}%") }
}

pub fn duration_ms(ms: u32) -> String {
    duration_in(ms, i18n::turkish())
}

fn duration_in(ms: u32, turkish: bool) -> String {
    if ms < 1000 {
        format!("{ms} ms")
    } else {
        format!("{} {}", decimal(f64::from(ms) / 1000.0, turkish), if turkish { "sn" } else { "s" })
    }
}

/// "just now", "12 min ago", "3 h ago", "yesterday", "5 days ago".
pub fn ago(then: u64, now: u64) -> String {
    ago_in(then, now, i18n::turkish())
}

fn ago_in(then: u64, now: u64, turkish: bool) -> String {
    let secs = now.saturating_sub(then);
    match (secs, turkish) {
        (0..60, false) => "just now".to_owned(),
        (0..60, true) => "az önce".to_owned(),
        (60..3600, false) => format!("{} min ago", secs / 60),
        (60..3600, true) => format!("{} dk önce", secs / 60),
        (3600..86_400, false) => format!("{} h ago", secs / 3600),
        (3600..86_400, true) => format!("{} sa önce", secs / 3600),
        (86_400..172_800, false) => "yesterday".to_owned(),
        (86_400..172_800, true) => "dün".to_owned(),
        (_, false) => format!("{} days ago", secs / 86_400),
        (_, true) => format!("{} gün önce", secs / 86_400),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_follow_language_decimal_separator() {
        assert_eq!(bytes_in(512, false), "512 B");
        assert_eq!(bytes_in(300 * 1024 * 1024, false), "300 MB");
        assert_eq!(bytes_in((9.84 * GB) as u64, false), "9.8 GB");
        assert_eq!(bytes_in((9.84 * GB) as u64, true), "9,8 GB");
        assert_eq!(bytes_in(16 * 1024 * 1024 * 1024, true), "16 GB");
        assert_eq!(bytes_in((127.6 * GB) as u64, false), "128 GB");
    }

    #[test]
    fn percent_sign_position_and_duration() {
        assert_eq!(percent_in(61.6, false), "62%");
        assert_eq!(percent_in(61.6, true), "%62");
        assert_eq!(percent_in(140.0, false), "100%");
        assert_eq!(duration_in(830, false), "830 ms");
        assert_eq!(duration_in(1250, false), "1.3 s");
        assert_eq!(duration_in(1250, true), "1,3 sn");
        assert_eq!(duration_in(2000, true), "2 sn");
    }

    #[test]
    fn ago_buckets() {
        assert_eq!(ago_in(100, 100, false), "just now");
        assert_eq!(ago_in(0, 720, false), "12 min ago");
        assert_eq!(ago_in(0, 720, true), "12 dk önce");
        assert_eq!(ago_in(0, 3 * 3600 + 5, false), "3 h ago");
        assert_eq!(ago_in(0, 90_000, false), "yesterday");
        assert_eq!(ago_in(0, 90_000, true), "dün");
        assert_eq!(ago_in(0, 5 * 86_400, false), "5 days ago");
        assert_eq!(ago_in(200, 100, false), "just now", "saat geri giderse eksi süre olmaz");
    }
}
