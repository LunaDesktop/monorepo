//! Date format shared by Luna's clock, calendar and panel.
//!
//! Settings live in `~/.config/luna/clock.conf` (the same ones used by
//! `luna-clock`), so a change in Settings takes effect immediately in the panel as well.
//!
//! The format is described by four independent choices: field range, digits/words,
//! day and month order, and separator.

use libluna_core::civil::CivilDate;
use libluna_core::config::{config_file, parse_pairs};
use luna_i18n::LunaI18n;

/// Whether to show only day and month, or also the year.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DateFields {
    /// Day and month (without the year).
    DayMonth,
    /// Day, month and year.
    #[default]
    DayMonthYear,
}

/// Whether to write the month as digits or as a name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DateStyle {
    /// `7.11.2026`
    #[default]
    Numeric,
    /// `7 November 2026`
    Words,
}

/// Day and month order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DateOrder {
    /// Day → month (`7.11.2026`).
    #[default]
    DayFirst,
    /// Month → day, as in English notation (`11/7/2026`).
    MonthFirst,
}

/// Separator in numeric format.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DateSeparator {
    #[default]
    Dot,
    Dash,
    Slash,
}

impl DateSeparator {
    pub fn ch(self) -> char {
        match self {
            DateSeparator::Dot => '.',
            DateSeparator::Dash => '-',
            DateSeparator::Slash => '/',
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            DateSeparator::Dot => ".",
            DateSeparator::Dash => "-",
            DateSeparator::Slash => "/",
        }
    }

    pub fn next(self) -> Self {
        match self {
            DateSeparator::Dot => DateSeparator::Dash,
            DateSeparator::Dash => DateSeparator::Slash,
            DateSeparator::Slash => DateSeparator::Dot,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            DateSeparator::Dot => "dot",
            DateSeparator::Dash => "dash",
            DateSeparator::Slash => "slash",
        }
    }

    pub fn from_key(value: &str) -> Option<Self> {
        match value.trim() {
            "dot" => Some(DateSeparator::Dot),
            "dash" => Some(DateSeparator::Dash),
            "slash" => Some(DateSeparator::Slash),
            _ => None,
        }
    }
}

impl DateFields {
    pub fn label(self, i18n: &LunaI18n) -> String {
        match self {
            DateFields::DayMonth => i18n.tr("Day and month").to_owned(),
            DateFields::DayMonthYear => i18n.tr("Day, month and year").to_owned(),
        }
    }

    pub fn next(self) -> Self {
        match self {
            DateFields::DayMonth => DateFields::DayMonthYear,
            DateFields::DayMonthYear => DateFields::DayMonth,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            DateFields::DayMonth => "day_month",
            DateFields::DayMonthYear => "day_month_year",
        }
    }

    pub fn from_key(value: &str) -> Option<Self> {
        match value.trim() {
            "day_month" => Some(DateFields::DayMonth),
            "day_month_year" => Some(DateFields::DayMonthYear),
            _ => None,
        }
    }
}

impl DateStyle {
    pub fn label(self, i18n: &LunaI18n) -> String {
        match self {
            DateStyle::Numeric => i18n.tr("Digits").to_owned(),
            DateStyle::Words => i18n.tr("Words").to_owned(),
        }
    }

    pub fn next(self) -> Self {
        match self {
            DateStyle::Numeric => DateStyle::Words,
            DateStyle::Words => DateStyle::Numeric,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            DateStyle::Numeric => "numeric",
            DateStyle::Words => "words",
        }
    }

    pub fn from_key(value: &str) -> Option<Self> {
        match value.trim() {
            "numeric" => Some(DateStyle::Numeric),
            "words" => Some(DateStyle::Words),
            _ => None,
        }
    }
}

impl DateOrder {
    pub fn label(self, i18n: &LunaI18n) -> String {
        match self {
            DateOrder::DayFirst => i18n.tr("Day then month").to_owned(),
            DateOrder::MonthFirst => i18n.tr("Month then day").to_owned(),
        }
    }

    pub fn next(self) -> Self {
        match self {
            DateOrder::DayFirst => DateOrder::MonthFirst,
            DateOrder::MonthFirst => DateOrder::DayFirst,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            DateOrder::DayFirst => "day_first",
            DateOrder::MonthFirst => "month_first",
        }
    }

    pub fn from_key(value: &str) -> Option<Self> {
        match value.trim() {
            "day_first" => Some(DateOrder::DayFirst),
            "month_first" => Some(DateOrder::MonthFirst),
            _ => None,
        }
    }
}

/// Month name as an i18n key (`tr` will translate it into the UI language).
pub fn month_name_key(month: u32) -> &'static str {
    match month {
        1 => "January",
        2 => "February",
        3 => "March",
        4 => "April",
        5 => "May",
        6 => "June",
        7 => "July",
        8 => "August",
        9 => "September",
        10 => "October",
        11 => "November",
        _ => "December",
    }
}

/// Weekday name as an i18n key (`0` = Monday).
pub fn weekday_name_key(weekday: u32) -> &'static str {
    match weekday % 7 {
        0 => "Monday",
        1 => "Tuesday",
        2 => "Wednesday",
        3 => "Thursday",
        4 => "Friday",
        5 => "Saturday",
        _ => "Sunday",
    }
}

/// Date format settings (shared by the header, calendar and panel).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DateFormat {
    pub fields: DateFields,
    pub style: DateStyle,
    pub order: DateOrder,
    pub separator: DateSeparator,
}

impl DateFormat {
    /// Loads the format from `~/.config/luna/clock.conf`.
    ///
    /// Missing file/keys = default values (day, month, year · digits · `.`).
    pub fn load() -> Self {
        let Some(path) = config_file("clock.conf") else {
            return Self::default();
        };
        std::fs::read_to_string(path)
            .map(|text| Self::parse(&text))
            .unwrap_or_default()
    }

    /// Parses the format from the contents of `clock.conf` (keys `date_fields`, etc.).
    pub fn parse(text: &str) -> Self {
        let mut format = Self::default();
        for (key, value) in parse_pairs(text) {
            match key.as_str() {
                "date_fields" => {
                    if let Some(fields) = DateFields::from_key(&value) {
                        format.fields = fields;
                    }
                }
                "date_style" => {
                    if let Some(style) = DateStyle::from_key(&value) {
                        format.style = style;
                    }
                }
                "date_order" => {
                    if let Some(order) = DateOrder::from_key(&value) {
                        format.order = order;
                    }
                }
                "date_separator" => {
                    if let Some(separator) = DateSeparator::from_key(&value) {
                        format.separator = separator;
                    }
                }
                _ => {}
            }
        }
        format
    }

    /// Date without weekday (e.g. for a holiday list).
    pub fn date(&self, date: CivilDate, i18n: &LunaI18n) -> String {
        match self.style {
            DateStyle::Numeric => {
                let day = format!("{:02}", date.day);
                let month = format!("{:02}", date.month);
                let sep = self.separator.ch();
                let body = if self.order == DateOrder::MonthFirst {
                    format!("{month}{sep}{day}")
                } else {
                    format!("{day}{sep}{month}")
                };
                if self.fields == DateFields::DayMonthYear {
                    format!("{body}{sep}{}", date.year)
                } else {
                    body
                }
            }
            DateStyle::Words => {
                let month = i18n.tr(month_name_key(date.month));
                let body = if self.order == DateOrder::MonthFirst {
                    format!("{month} {}", date.day)
                } else {
                    format!("{} {month}", date.day)
                };
                if self.fields == DateFields::DayMonthYear {
                    if self.order == DateOrder::MonthFirst {
                        format!("{body}, {}", date.year)
                    } else {
                        format!("{body} {}", date.year)
                    }
                } else {
                    body
                }
            }
        }
    }

    /// Date with weekday (clock header, day details, panel).
    pub fn full(&self, date: CivilDate, i18n: &LunaI18n) -> String {
        format!(
            "{}, {}",
            i18n.tr(weekday_name_key(date.weekday())),
            self.date(date, i18n)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_follow_all_four_choices() {
        let date = CivilDate::from_ymd(2026, 10, 31);
        let mut format = DateFormat::default();
        let i18n = crate::i18n::new("en");
        assert_eq!(format.date(date, &i18n), "31.10.2026");

        format.fields = DateFields::DayMonth;
        assert_eq!(format.date(date, &i18n), "31.10");

        format.style = DateStyle::Words;
        let october = i18n.tr(month_name_key(10));
        assert_eq!(format.date(date, &i18n), format!("31 {october}"));
        assert_eq!(
            format.full(date, &i18n),
            format!("{}, 31 {october}", i18n.tr("Saturday"))
        );

        format.fields = DateFields::DayMonthYear;
        format.order = DateOrder::MonthFirst;
        assert_eq!(format.date(date, &i18n), format!("{october} 31, 2026"));

        format.style = DateStyle::Numeric;
        format.separator = DateSeparator::Slash;
        assert_eq!(format.date(date, &i18n), "10/31/2026");
        format.order = DateOrder::DayFirst;
        assert_eq!(format.date(date, &i18n), "31/10/2026");
        format.separator = DateSeparator::Dash;
        assert_eq!(format.date(date, &i18n), "31-10-2026");
    }

    #[test]
    fn parses_clock_conf_keys_and_ignores_unknown_values() {
        let format = DateFormat::parse(
            "auto_theme = 1\ndate_fields = day_month\ndate_style = words\n\
             date_order = month_first\ndate_separator = slash\n",
        );
        assert_eq!(format.fields, DateFields::DayMonth);
        assert_eq!(format.style, DateStyle::Words);
        assert_eq!(format.order, DateOrder::MonthFirst);
        assert_eq!(format.separator, DateSeparator::Slash);

        assert_eq!(
            DateFormat::parse("date_style = xyz\ndate_separator = ??\n"),
            DateFormat::default()
        );
    }
}
