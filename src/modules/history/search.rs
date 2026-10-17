//! Casamento da busca com metadados e transcrição.

#[cfg(test)]
use crate::modules::history::model::Session;
use crate::modules::history::model::{Message, Role};

/// Letra sem acento: `ç` → `c`, `ã` → `a`. Cobre o Latin-1 e o Latin
/// Extended-A, o que basta para português, espanhol, francês e afins.
fn strip_accent(c: char) -> char {
    match c {
        'à'..='å' | 'ā' | 'ă' | 'ą' => 'a',
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => 'c',
        'è'..='ë' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' => 'e',
        'ì'..='ï' | 'ĩ' | 'ī' | 'ĭ' | 'į' => 'i',
        'ñ' | 'ń' | 'ņ' | 'ň' => 'n',
        'ò'..='ö' | 'ø' | 'ō' | 'ŏ' | 'ő' => 'o',
        'ù'..='ü' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => 'u',
        'ý' | 'ÿ' => 'y',
        'ś' | 'ş' | 'š' => 's',
        'ź' | 'ż' | 'ž' => 'z',
        'ğ' => 'g',
        'ł' => 'l',
        'ř' => 'r',
        'ţ' | 'ť' => 't',
        _ => c,
    }
}

/// Texto normalizado para busca: minúsculas e sem acento ("Código" → "codigo").
pub(crate) fn fold(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(strip_accent)
        .collect()
}

/// Título, projeto, id ou o texto da conversa (`needle` e `text` já passados
/// por [`fold`]). A lista usa os metadados pré-calculados; fica para os testes.
#[cfg(test)]
pub(crate) fn matches_query(session: &Session, needle: &str, text: Option<&String>) -> bool {
    fold(&session.title).contains(needle)
        || fold(&session.project).contains(needle)
        || fold(&session.id).contains(needle)
        || text.is_some_and(|text| text.contains(needle))
}

/// Trechos de `text` que casam com `needle` (já passado por [`fold`]), sem
/// diferenciar maiúsculas nem acentos. Os intervalos são do texto original.
pub(crate) fn match_ranges(text: &str, needle: &str) -> Vec<std::ops::Range<usize>> {
    if needle.is_empty() {
        return Vec::new();
    }
    // Para cada byte do texto normalizado, onde começa e termina o caractere
    // original que o gerou.
    let mut folded = String::with_capacity(text.len());
    let mut origin: Vec<(usize, usize)> = Vec::with_capacity(text.len());
    for (start, c) in text.char_indices() {
        let end = start + c.len_utf8();
        for lower in c.to_lowercase().map(strip_accent) {
            folded.push(lower);
            origin.extend(std::iter::repeat_n((start, end), lower.len_utf8()));
        }
    }
    let mut out: Vec<std::ops::Range<usize>> = Vec::new();
    for (at, found) in folded.match_indices(needle) {
        let range = origin[at].0..origin[at + found.len() - 1].1;
        if out.last().is_none_or(|last| last.end <= range.start) {
            out.push(range);
        }
    }
    out
}

/// Rebuilds messages from the plain transcript kept in a trash snapshot.
pub(crate) fn transcript_messages(text: &str) -> Vec<Message> {
    pub(crate) fn flush(out: &mut Vec<Message>, role: &mut Option<Role>, buffer: &mut String) {
        if let Some(role) = role.take() {
            let body = buffer.trim();
            if !body.is_empty() {
                out.push(Message {
                    role,
                    text: body.to_string(),
                });
            }
            buffer.clear();
        }
    }

    let mut out = Vec::new();
    let mut role = None;
    let mut buffer = String::new();

    for line in text.lines() {
        if let Some(marker) = line.strip_prefix("## ") {
            match marker.trim() {
                "USER" => {
                    flush(&mut out, &mut role, &mut buffer);
                    role = Some(Role::User);
                }
                "ASSISTANT" => {
                    flush(&mut out, &mut role, &mut buffer);
                    role = Some(Role::Assistant);
                }
                "SYSTEM" => {
                    flush(&mut out, &mut role, &mut buffer);
                    role = Some(Role::System);
                }
                "TOOL" => {
                    flush(&mut out, &mut role, &mut buffer);
                    role = Some(Role::Tool);
                }
                "CONVERSA" => {
                    flush(&mut out, &mut role, &mut buffer);
                    role = Some(Role::Other);
                }
                // Markdown headings inside a message are not turn markers.
                _ => {
                    buffer.push_str(line);
                    buffer.push('\n');
                }
            }
        } else if let Some(tool) = line.strip_prefix("[tool] ") {
            flush(&mut out, &mut role, &mut buffer);
            if !tool.trim().is_empty() {
                out.push(Message {
                    role: Role::Tool,
                    text: tool.trim().to_string(),
                });
            }
        } else {
            buffer.push_str(line);
            buffer.push('\n');
        }
    }
    flush(&mut out, &mut role, &mut buffer);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::history::model::{Message, Role, Session, Source, transcript};
    use crate::modules::history::ui::list::row_meta;

    #[test]
    fn finds_matches_ignoring_case() {
        assert_eq!(
            match_ranges("Erro no Parser, outro erro", "erro"),
            vec![0..4, 22..26]
        );
        assert!(match_ranges("abc", "").is_empty());
        assert_eq!(match_ranges("Ação ação", &fold("ação")), vec![0..6, 7..13]);
    }

    #[test]
    fn ignores_accents() {
        assert_eq!(fold("Código AÇÃO"), "codigo acao");
        // "codigo" acha "Código" e o destaque cobre os bytes originais.
        let text = "Veja o Código";
        let ranges = match_ranges(text, &fold("codigo"));
        assert_eq!(ranges, vec![7..14]);
        assert_eq!(&text[ranges[0].clone()], "Código");
        // E o contrário: buscar com acento acha sem acento.
        assert_eq!(match_ranges("o codigo", &fold("código")), vec![2..8]);
    }

    #[test]
    fn parses_transcript_snapshot() {
        let messages = vec![
            Message {
                role: Role::User,
                text: "oi".into(),
            },
            Message {
                role: Role::Tool,
                text: "shell".into(),
            },
            Message {
                role: Role::Assistant,
                text: "olá\n\n## detalhe".into(),
            },
        ];
        let parsed = transcript_messages(&transcript(&messages));
        assert_eq!(parsed.len(), 3);
        assert_eq!(parsed[2].role, Role::Assistant);
        assert!(parsed[2].text.contains("## detalhe"));
    }

    #[test]
    fn query_matches_metadata_and_transcript() {
        let session = Session {
            source: Source::Claude,
            id: "abc-123".to_string(),
            title: "Corrigir o parser".to_string(),
            project: "/home/eu/dev/chathist".to_string(),
            updated: 0,
            preview: String::new(),
            model: "claude-opus-5-5".to_string(),
        };
        assert_eq!(row_meta(&session, Some(42)), "42 msgs · opus-5-5");
        assert_eq!(row_meta(&session, None), "opus-5-5");
        assert!(matches_query(&session, "parser", None));
        assert!(matches_query(&session, "chathist", None));
        assert!(matches_query(&session, "abc", None));
        assert!(!matches_query(&session, "borboleta", None));

        let text = "discutimos o bug do sqlite na sessão".to_string();
        assert!(matches_query(&session, "sqlite", Some(&text)));
        assert!(!matches_query(&session, "sqlite", None));
    }
}
