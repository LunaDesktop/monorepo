//! Wspólny typ błędu — czytelne komunikaty bez zależności zewnętrznych.

use std::fmt;

use libluna_i18n::LunaI18n;

/// Błąd narzędzia: klucz katalogu tłumaczeń + argumenty.
///
/// `Display` renderuje klucz z podstawionymi argumentami (awaryjnie, po angielsku),
/// a [`Error::localized`] tłumaczy komunikat przez katalog pakietu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    key: String,
    args: Vec<(String, String)>,
}

impl Error {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            key: message.into(),
            args: Vec::new(),
        }
    }

    pub fn args(key: impl Into<String>, args: &[(&str, String)]) -> Self {
        Self {
            key: key.into(),
            args: args
                .iter()
                .map(|(name, value)| ((*name).to_owned(), value.clone()))
                .collect(),
        }
    }

    pub fn key(&self) -> &str {
        &self.key
    }

    pub fn localized(&self, i18n: &LunaI18n) -> String {
        if self.args.is_empty() {
            return i18n.tr(&self.key).to_owned();
        }
        let refs: Vec<(&str, &str)> = self
            .args
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
            .collect();
        i18n.tr_args(&self.key, &refs)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut out = self.key.clone();
        for (name, value) in &self.args {
            out = out.replace(&format!("{{{name}}}"), value);
        }
        f.write_str(&out)
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(err: std::io::Error) -> Self {
        Self::new(err.to_string())
    }
}

impl From<String> for Error {
    fn from(message: String) -> Self {
        Self::new(message)
    }
}

impl From<&str> for Error {
    fn from(message: &str) -> Self {
        Self::new(message)
    }
}

pub type Result<T> = std::result::Result<T, Error>;

#[macro_export]
macro_rules! err {
    ($key:expr $(, $name:ident = $value:expr)* $(,)?) => {
        $crate::error::Error::args(
            $key,
            &[$((stringify!($name), ($value).to_string())),*],
        )
    };
}

#[macro_export]
macro_rules! bail {
    ($($arg:tt)*) => {
        return ::std::result::Result::Err($crate::bail_error!($($arg)*))
    };
}

#[macro_export]
macro_rules! bail_error {
    ($key:expr $(, $name:ident = $value:expr)* $(,)?) => {
        $crate::err!($key $(, $name = $value)*)
    };
}

#[macro_export]
macro_rules! ensure {
    ($condition:expr, $($arg:tt)*) => {
        if !$condition {
            $crate::bail!($($arg)*);
        }
    };
}
