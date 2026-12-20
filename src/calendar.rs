//! Pure calendar math for the month grid (Monday-first, Indonesian names). No GTK here so it
//! can be unit-tested.

pub const MONTHS: [&str; 12] = [
    "Januari", "Februari", "Maret", "April", "Mei", "Juni",
    "Juli", "Agustus", "September", "Oktober", "November", "Desember",
];
pub const WEEKDAYS: [&str; 7] = ["Sen", "Sel", "Rab", "Kam", "Jum", "Sab", "Min"];

pub fn is_leap(y: i32) -> bool {
    (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
}

pub fn days_in_month(y: i32, m: u32) -> u32 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ => if is_leap(y) { 29 } else { 28 },
    }
}

/// Day of week, Monday = 0 ... Sunday = 6 (Sakamoto's algorithm).
pub fn weekday_mon0(y: i32, m: u32, d: u32) -> u32 {
    const T: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let yy = if m < 3 { y - 1 } else { y };
    let sun0 = (yy + yy / 4 - yy / 100 + yy / 400 + T[(m - 1) as usize] + d as i32).rem_euclid(7);
    ((sun0 + 6) % 7) as u32
}

/// Month `delta` months away from (y, m).
pub fn shift(y: i32, m: u32, delta: i32) -> (i32, u32) {
    let idx = y * 12 + (m as i32 - 1) + delta;
    (idx.div_euclid(12), (idx.rem_euclid(12) + 1) as u32)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Which { Prev, Cur, Next }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    pub day: u32,
    pub which: Which,
    /// Column 0..=6 (Monday-first); 5 and 6 are the weekend.
    pub col: u32,
}

/// Always 6 rows x 7 columns = 42 cells so the widget keeps a constant height.
pub fn grid(y: i32, m: u32) -> [Cell; 42] {
    let lead = weekday_mon0(y, m, 1);
    let (py, pm) = shift(y, m, -1);
    let prev_days = days_in_month(py, pm);
    let cur_days = days_in_month(y, m);
    let mut out = [Cell { day: 1, which: Which::Cur, col: 0 }; 42];
    for (i, cell) in out.iter_mut().enumerate() {
        let i = i as u32;
        let col = i % 7;
        *cell = if i < lead {
            Cell { day: prev_days - (lead - 1 - i), which: Which::Prev, col }
        } else if i < lead + cur_days {
            Cell { day: i - lead + 1, which: Which::Cur, col }
        } else {
            Cell { day: i - lead - cur_days + 1, which: Which::Next, col }
        };
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_weekdays() {
        assert_eq!(weekday_mon0(2026, 12, 15), 1, "Tue 15 Dec 2026");
        assert_eq!(weekday_mon0(2026, 12, 1), 1, "Tue 1 Dec 2026");
        assert_eq!(weekday_mon0(2000, 1, 1), 5, "Sat 1 Jan 2000");
        assert_eq!(weekday_mon0(2024, 2, 29), 3, "Thu 29 Feb 2024");
        assert_eq!(weekday_mon0(2026, 8, 17), 0, "Mon 17 Aug 2026");
        assert_eq!(weekday_mon0(2026, 11, 1), 6, "Sun 1 Nov 2026");
    }

    #[test]
    fn month_lengths_and_leap_years() {
        assert_eq!(days_in_month(2024, 2), 29);
        assert_eq!(days_in_month(2026, 2), 28);
        assert_eq!(days_in_month(1900, 2), 28);
        assert_eq!(days_in_month(2000, 2), 29);
        assert_eq!(days_in_month(2026, 12), 31);
        assert_eq!(days_in_month(2026, 4), 30);
    }

    #[test]
    fn shifting_months_wraps_years() {
        assert_eq!(shift(2026, 12, 1), (2027, 1));
        assert_eq!(shift(2026, 1, -1), (2025, 12));
        assert_eq!(shift(2026, 6, 0), (2026, 6));
        assert_eq!(shift(2026, 3, -15), (2024, 12));
    }

    #[test]
    fn december_2026_grid() {
        let g = grid(2026, 12);
        // Dec 1 is a Tuesday -> one leading cell from November (30).
        assert_eq!((g[0].day, g[0].which), (30, Which::Prev));
        assert_eq!((g[1].day, g[1].which), (1, Which::Cur));
        assert_eq!((g[31].day, g[31].which), (31, Which::Cur));
        assert_eq!((g[32].day, g[32].which), (1, Which::Next));
        assert_eq!(g[41].day, 10, "index 32 is the 1st of January, so 41 is the 10th");
        assert_eq!(g.iter().filter(|c| c.which == Which::Cur).count(), 31);
        assert!(g.iter().enumerate().all(|(i, c)| c.col == (i as u32) % 7));
    }

    #[test]
    fn month_starting_on_monday_has_no_leading_days() {
        // 1 Jun 2026 is a Monday.
        let g = grid(2026, 6);
        assert_eq!((g[0].day, g[0].which), (1, Which::Cur));
    }
}
