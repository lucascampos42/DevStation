//! Filtro de período e ordenação da lista.

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Period {
    Any,
    Today,
    Week,
    Month,
    Older,
}

impl Period {
    pub(crate) const ALL: [Period; 5] = [
        Period::Any,
        Period::Today,
        Period::Week,
        Period::Month,
        Period::Older,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Period::Any => "Tudo",
            Period::Today => "Hoje",
            Period::Week => "7 dias",
            Period::Month => "30 dias",
            Period::Older => "Mais antigas",
        }
    }

    pub(crate) fn key(self) -> &'static str {
        match self {
            Period::Any => "any",
            Period::Today => "today",
            Period::Week => "week",
            Period::Month => "month",
            Period::Older => "older",
        }
    }

    pub(crate) fn from_key(key: &str) -> Period {
        match key {
            "today" => Period::Today,
            "week" => Period::Week,
            "month" => Period::Month,
            "older" => Period::Older,
            _ => Period::Any,
        }
    }

    /// `updated` em milissegundos; "Hoje" segue o dia do calendário local.
    pub(crate) fn contains(self, updated: i64, now: chrono::DateTime<chrono::Local>) -> bool {
        let day = chrono::Duration::days(1);
        let age = now.timestamp_millis() - updated;
        match self {
            Period::Any => true,
            Period::Today => chrono::DateTime::from_timestamp_millis(updated)
                .map(|t| t.with_timezone(&chrono::Local).date_naive() == now.date_naive())
                .unwrap_or(false),
            Period::Week => age <= (day * 7).num_milliseconds(),
            Period::Month => age <= (day * 30).num_milliseconds(),
            Period::Older => age > (day * 30).num_milliseconds(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SortBy {
    Recent,
    Oldest,
    Name,
    Longest,
}

impl SortBy {
    pub(crate) const ALL: [SortBy; 4] = [
        SortBy::Recent,
        SortBy::Oldest,
        SortBy::Name,
        SortBy::Longest,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            SortBy::Recent => "Mais recentes",
            SortBy::Oldest => "Mais antigas",
            SortBy::Name => "Nome",
            SortBy::Longest => "Mais mensagens",
        }
    }

    /// Rótulo curto para a pílula da barra de filtros.
    pub(crate) fn short_label(self) -> &'static str {
        match self {
            SortBy::Recent => "Recentes",
            SortBy::Oldest => "Antigas",
            SortBy::Name => "Nome",
            SortBy::Longest => "Maiores",
        }
    }

    pub(crate) fn key(self) -> &'static str {
        match self {
            SortBy::Recent => "recent",
            SortBy::Oldest => "oldest",
            SortBy::Name => "name",
            SortBy::Longest => "longest",
        }
    }

    pub(crate) fn from_key(key: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|s| s.key() == key)
            .unwrap_or(SortBy::Recent)
    }

    pub(crate) fn by_date(self) -> bool {
        matches!(self, SortBy::Recent | SortBy::Oldest)
    }
}
