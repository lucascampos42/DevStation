//! Formatação de números para a interface: bytes, taxas e nomes longos.

pub(crate) fn fmt_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let value = bytes as f64;
    if value >= GB {
        format!("{:.1} GB", value / GB)
    } else if value >= MB {
        format!("{:.0} MB", value / MB)
    } else if value >= KB {
        format!("{:.0} KB", value / KB)
    } else {
        format!("{bytes} B")
    }
}

pub(crate) fn fmt_rate(bytes_per_second: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let value = bytes_per_second as f64;
    if value >= GB {
        format!("{:.1} GB/s", value / GB)
    } else if value >= MB {
        format!("{:.1} MB/s", value / MB)
    } else if value >= KB {
        format!("{:.0} KB/s", value / KB)
    } else {
        format!("{bytes_per_second} B/s")
    }
}

/// Corta pelo número de caracteres (não bytes) e marca o corte.
pub(crate) fn elide(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_bytes_and_rates() {
        assert_eq!(fmt_bytes(0), "0 B");
        assert_eq!(fmt_bytes(1536), "2 KB");
        assert_eq!(fmt_bytes(3 * 1024 * 1024), "3 MB");
        assert_eq!(fmt_bytes(10 * 1024 * 1024 * 1024), "10.0 GB");
        assert_eq!(fmt_rate(0), "0 B/s");
        assert_eq!(fmt_rate(2 * 1024 * 1024), "2.0 MB/s");
    }

    #[test]
    fn elides_long_names_on_char_boundary() {
        assert_eq!(elide("curto", 10), "curto");
        assert_eq!(elide("abcdefghij", 5), "abcd…");
        assert_eq!(elide("açãoção", 4), "açã…");
    }
}
