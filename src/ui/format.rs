//! Numbers and dates as the interface shows them, in the language of the app and local time.

use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};

use crate::lang::text;
use crate::store::GroupKind;

/// `12,480`, with a comma for thousands.
pub fn count(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

pub fn bytes(n: u64) -> String {
    const MB: f64 = 1024.0 * 1024.0;
    let n = n as f64;
    if n < MB {
        format!("{} KB", (n / 1024.0).round().max(1.0))
    } else if n < 1024.0 * MB {
        format!("{:.1} MB", n / MB)
    } else {
        format!("{:.2} GB", n / (1024.0 * MB))
    }
}

/// «Hoy», «Ayer» or «Diciembre de 2026». Favourites have no title.
pub fn group_label(kind: &GroupKind) -> String {
    match kind {
        GroupKind::Today => text().today.into(),
        GroupKind::Yesterday => text().yesterday.into(),
        GroupKind::Favorites => String::new(),
        GroupKind::Month { year, month } => {
            (text().month_of_year)(text().months[(*month as usize - 1) % 12], *year)
        }
    }
}

/// «Dic», for the month picker.
pub fn month_cell(month: u32) -> String {
    let short = text().months_short[(month as usize - 1) % 12];
    short[..1].to_uppercase() + &short[1..]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalTime {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
}

impl LocalTime {
    /// From Unix milliseconds, in the time zone of Windows.
    pub fn from_ms(ms: i64) -> LocalTime {
        const EPOCH_DIFFERENCE_MS: i64 = 11_644_473_600_000;
        let ticks = ((ms + EPOCH_DIFFERENCE_MS).max(0) as u64) * 10_000;
        let file_time = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
        let (mut utc, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default());
        unsafe {
            let _ = FileTimeToSystemTime(&file_time, &mut utc);
            if SystemTimeToTzSpecificLocalTime(None, &utc, &mut local).is_err() {
                local = utc;
            }
        }
        LocalTime {
            year: local.wYear as i32,
            month: local.wMonth as u32,
            day: local.wDay as u32,
            hour: local.wHour as u32,
            minute: local.wMinute as u32,
        }
    }

    /// Days since a fixed date, to count whole days between two dates.
    fn day_number(&self) -> i64 {
        let (y, m) = if self.month <= 2 { (self.year - 1, self.month + 9) } else { (self.year, self.month - 3) };
        let y = y as i64;
        365 * y + y.div_euclid(4) - y.div_euclid(100) + y.div_euclid(400)
            + (153 * m as i64 + 2) / 5
            + self.day as i64
    }
}

/// `13:02` today, `ayer`, `22 dic` this year, `22 dic 25` before.
pub fn when(at: LocalTime, now: LocalTime) -> String {
    match now.day_number() - at.day_number() {
        ..=0 => format!("{:02}:{:02}", at.hour, at.minute),
        1 => text().yesterday_short.into(),
        _ => {
            let day = format!("{} {}", at.day, text().months_short[(at.month as usize + 11) % 12]);
            if at.year == now.year { day } else { format!("{day} {:02}", at.year.rem_euclid(100)) }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lang;

    fn t(year: i32, month: u32, day: u32, hour: u32, minute: u32) -> LocalTime {
        LocalTime { year, month, day, hour, minute }
    }

    #[test]
    fn thousands_use_commas() {
        assert_eq!(count(0), "0");
        assert_eq!(count(846), "846");
        assert_eq!(count(12480), "12,480");
        assert_eq!(count(1234567), "1,234,567");
    }

    #[test]
    fn when_follows_the_calendar_not_24_hours() {
        let now = t(2027, 1, 1, 0, 5);
        assert_eq!(when(t(2027, 1, 1, 0, 1), now), "00:01");
        assert_eq!(when(t(2026, 12, 31, 23, 59), now), "ayer");
        assert_eq!(when(t(2026, 12, 22, 8, 0), now), "22 dic 26");
        assert_eq!(when(t(2027, 3, 1, 9, 0), t(2027, 3, 4, 9, 0)), "1 mar");
        // 2028 is a leap year.
        assert_eq!(when(t(2028, 2, 29, 9, 0), t(2028, 3, 1, 9, 0)), "ayer");
    }

    #[test]
    fn labels() {
        assert_eq!(group_label(&GroupKind::Month { year: 2026, month: 12 }), "Diciembre de 2026");
        lang::with("en", || {
            assert_eq!(group_label(&GroupKind::Month { year: 2026, month: 12 }), "December 2026");
            assert_eq!(group_label(&GroupKind::Yesterday), "Yesterday");
            assert_eq!(month_cell(1), "Jan");
            assert_eq!(when(t(2026, 12, 22, 8, 0), t(2026, 12, 24, 8, 0)), "22 Dec");
            assert_eq!(when(t(2026, 12, 23, 8, 0), t(2026, 12, 24, 8, 0)), "yesterday");
        });
        assert_eq!(month_cell(1), "Ene");
        assert_eq!(bytes(500), "1 KB");
        assert_eq!(bytes(5 * 1024 * 1024 / 2), "2.5 MB");
    }

    #[test]
    fn local_time_reads_unix_ms() {
        let a = LocalTime::from_ms(1_700_000_000_000);
        assert_eq!((a.year, a.month), (2023, 11));
        assert_eq!(a.minute, 13 + if a.minute == 43 { 30 } else { 0 }, "whole or half hour zones");
    }
}
