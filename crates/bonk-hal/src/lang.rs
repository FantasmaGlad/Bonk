#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Lang {
    En,
    /// Development language; a real launch always picks one explicitly.
    #[default]
    Fr,
}

impl Lang {
    #[must_use]
    pub fn pick(self, en: &'static str, fr: &'static str) -> &'static str {
        match self {
            Self::En => en,
            Self::Fr => fr,
        }
    }
}

/// Decimal units, as vendors state sizes. Truncated, never rounded up: a drive never looks bigger than it is.
#[must_use]
pub fn format_size(bytes: u64, lang: Lang) -> String {
    let (units, separator, byte) = match lang {
        Lang::En => (["TB", "GB", "MB", "KB"], '.', "B"),
        Lang::Fr => (["To", "Go", "Mo", "Ko"], ',', "o"),
    };
    let factors = [1_000_000_000_000, 1_000_000_000, 1_000_000, 1_000];
    for (factor, unit) in factors.into_iter().zip(units) {
        if bytes >= factor {
            // Computed wide: `bytes * 10` overflows a u64 above 1.8 EB.
            let tenths = u128::from(bytes) * 10 / u128::from(factor);
            return format!("{}{separator}{} {unit}", tenths / 10, tenths % 10);
        }
    }
    format!("{bytes} {byte}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readable_sizes() {
        assert_eq!(format_size(0, Lang::En), "0 B");
        assert_eq!(format_size(999, Lang::Fr), "999 o");
        assert_eq!(format_size(999_999, Lang::En), "999.9 KB");
        assert_eq!(format_size(999_999, Lang::Fr), "999,9 Ko");
        assert_eq!(format_size(1_000_000, Lang::En), "1.0 MB");
        assert_eq!(format_size(16_008_609_792, Lang::En), "16.0 GB");
        assert_eq!(format_size(16_008_609_792, Lang::Fr), "16,0 Go");
        assert_eq!(format_size(512_110_190_592, Lang::En), "512.1 GB");
        assert_eq!(format_size(u64::MAX, Lang::En), "18446744.0 TB");
        assert_eq!(format_size(2_000_398_934_016, Lang::Fr), "2,0 To");
        assert_eq!(format_size(15_999_999_999, Lang::En), "15.9 GB");
    }
}
