use crate::checker::{Correction, CorrectionType};

/// Règles de grammaire française
pub struct GrammarRules;

/// Résultat d'une recherche de pattern dans le texte original via sa version lowercase
struct PatternMatch {
    /// Position de début dans le texte original (byte offset)
    start: usize,
    /// Position de fin dans le texte original (byte offset)
    end: usize,
}

/// Construit une table de correspondance byte-offset : lowercase → original.
/// Pour chaque byte index dans la chaîne lowercase, on stocke le byte index
/// correspondant dans la chaîne originale.
fn build_lower_to_orig_map(text: &str) -> (String, Vec<usize>) {
    let mut lower = String::with_capacity(text.len());
    let mut map: Vec<usize> = Vec::with_capacity(text.len() + 1);

    for (orig_byte_pos, ch) in text.char_indices() {
        for lc in ch.to_lowercase() {
            let start_in_lower = lower.len();
            lower.push(lc);
            let added = lower.len() - start_in_lower;
            for _ in 0..added {
                map.push(orig_byte_pos);
            }
        }
    }
    // Sentinelle de fin : pointe vers la fin du texte original
    map.push(text.len());

    (lower, map)
}

/// Cherche `pattern` (déjà en minuscules) dans la version lowercase du texte
/// et retourne les positions correspondantes dans le texte original.
fn find_pattern_in_text(lower: &str, map: &[usize], pattern: &str) -> Option<PatternMatch> {
    if let Some(pos_in_lower) = lower.find(pattern) {
        let end_in_lower = pos_in_lower + pattern.len();
        let orig_start = map[pos_in_lower];
        let orig_end = map[end_in_lower];
        Some(PatternMatch {
            start: orig_start,
            end: orig_end,
        })
    } else {
        None
    }
}

impl GrammarRules {
    pub fn new() -> Self {
        GrammarRules
    }

    /// Vérifie toutes les règles de grammaire sur un texte
    pub fn check(&self, text: &str) -> Vec<Correction> {
        let mut corrections = Vec::new();

        corrections.extend(self.check_double_spaces(text));
        corrections.extend(self.check_punctuation_spaces(text));
        corrections.extend(self.check_repeated_words(text));
        corrections.extend(self.check_common_grammar(text));
        corrections.extend(self.check_capitalization(text));

        corrections
    }

    /// Vérifie les doubles espaces
    fn check_double_spaces(&self, text: &str) -> Vec<Correction> {
        let mut corrections = Vec::new();
        let mut i = 0;
        let bytes = text.as_bytes();

        while i < bytes.len().saturating_sub(1) {
            if bytes[i] == b' ' && bytes[i + 1] == b' ' {
                let start = i;
                let mut end = i + 1;
                while end < bytes.len() && bytes[end] == b' ' {
                    end += 1;
                }
                corrections.push(Correction {
                    start,
                    end,
                    original: text[start..end].to_string(),
                    suggestions: vec![" ".to_string()],
                    explanation: "Espaces multiples détectés. Un seul espace suffit.".to_string(),
                    correction_type: CorrectionType::Typography,
                    confidence: 1.0,
                });
                i = end;
            } else {
                i += 1;
            }
        }

        corrections
    }

    /// Vérifie les espaces avant la ponctuation (règle typographique française)
    fn check_punctuation_spaces(&self, text: &str) -> Vec<Correction> {
        let mut corrections = Vec::new();
        let chars: Vec<char> = text.chars().collect();

        let mut byte_offset = 0;
        for (i, &c) in chars.iter().enumerate() {
            let char_len = c.len_utf8();

            // En français : espace insécable avant ; : ! ?
            if matches!(c, ';' | ':' | '!' | '?') {
                if i > 0 && chars[i - 1] != ' ' && chars[i - 1] != '\u{00A0}' {
                    corrections.push(Correction {
                        start: byte_offset,
                        end: byte_offset + char_len,
                        original: c.to_string(),
                        suggestions: vec![format!(" {}", c)],
                        explanation: format!(
                            "En typographie française, il faut une espace avant « {} ».",
                            c
                        ),
                        correction_type: CorrectionType::Typography,
                        confidence: 0.9,
                    });
                }
            }

            // Pas d'espace avant , et .
            if matches!(c, ',' | '.') {
                if i > 0 && chars[i - 1] == ' ' {
                    let space_byte_offset = byte_offset - 1;
                    corrections.push(Correction {
                        start: space_byte_offset,
                        end: byte_offset + char_len,
                        original: format!(" {}", c),
                        suggestions: vec![c.to_string()],
                        explanation: format!(
                            "Pas d'espace avant « {} » en français.",
                            c
                        ),
                        correction_type: CorrectionType::Typography,
                        confidence: 0.95,
                    });
                }
            }

            byte_offset += char_len;
        }

        corrections
    }

    /// Détecte les mots répétés consécutivement
    fn check_repeated_words(&self, text: &str) -> Vec<Correction> {
        let mut corrections = Vec::new();
        let words: Vec<(usize, &str)> = self.word_positions(text);

        for window in words.windows(2) {
            let (_, word1) = window[0];
            let (pos2, word2) = window[1];

            if word1.to_lowercase() == word2.to_lowercase()
                && !matches!(word1.to_lowercase().as_str(), "très" | "oui" | "non" | "là")
            {
                let end = pos2 + word2.len();
                corrections.push(Correction {
                    start: pos2,
                    end,
                    original: word2.to_string(),
                    suggestions: vec![],
                    explanation: format!(
                        "Le mot « {} » est répété. Supprimez le doublon ou reformulez.",
                        word1
                    ),
                    correction_type: CorrectionType::Grammar,
                    confidence: 0.85,
                });
            }
        }

        corrections
    }

    /// Vérifie des règles de grammaire courantes
    fn check_common_grammar(&self, text: &str) -> Vec<Correction> {
        let mut corrections = Vec::new();
        let (lower, map) = build_lower_to_orig_map(text);

        // Règle : "malgré que" → incorrect, utiliser "bien que"
        if let Some(m) = find_pattern_in_text(&lower, &map, "malgré que") {
            corrections.push(Correction {
                start: m.start,
                end: m.end,
                original: text[m.start..m.end].to_string(),
                suggestions: vec!["bien que".to_string()],
                explanation: "« Malgré que » est considéré comme incorrect en français soutenu. Préférez « bien que » suivi du subjonctif.".to_string(),
                correction_type: CorrectionType::Grammar,
                confidence: 0.8,
            });
        }

        // Règle : "comme même" → "quand même"
        if let Some(m) = find_pattern_in_text(&lower, &map, "comme même") {
            corrections.push(Correction {
                start: m.start,
                end: m.end,
                original: text[m.start..m.end].to_string(),
                suggestions: vec!["quand même".to_string()],
                explanation: "L'expression correcte est « quand même » et non « comme même ».".to_string(),
                correction_type: CorrectionType::CommonMistake,
                confidence: 0.95,
            });
        }

        // Règle : "au jour d'aujourd'hui" → pléonasme
        if let Some(m) = find_pattern_in_text(&lower, &map, "au jour d'aujourd'hui") {
            corrections.push(Correction {
                start: m.start,
                end: m.end,
                original: text[m.start..m.end].to_string(),
                suggestions: vec!["aujourd'hui".to_string()],
                explanation: "« Au jour d'aujourd'hui » est un pléonasme. « Aujourd'hui » suffit.".to_string(),
                correction_type: CorrectionType::Grammar,
                confidence: 0.9,
            });
        }

        // Règle : "autant pour moi" → "au temps pour moi"
        if let Some(m) = find_pattern_in_text(&lower, &map, "autant pour moi") {
            corrections.push(Correction {
                start: m.start,
                end: m.end,
                original: text[m.start..m.end].to_string(),
                suggestions: vec!["au temps pour moi".to_string()],
                explanation: "L'expression consacrée est « au temps pour moi » (origine militaire).".to_string(),
                correction_type: CorrectionType::CommonMistake,
                confidence: 0.7,
            });
        }

        // Règle : "soit disant" → "soi-disant"
        if let Some(m) = find_pattern_in_text(&lower, &map, "soit disant") {
            corrections.push(Correction {
                start: m.start,
                end: m.end,
                original: text[m.start..m.end].to_string(),
                suggestions: vec!["soi-disant".to_string()],
                explanation: "L'orthographe correcte est « soi-disant » (avec un trait d'union et sans t à soi).".to_string(),
                correction_type: CorrectionType::CommonMistake,
                confidence: 0.95,
            });
        }

        // Règle : "je suis allé" quand on dit "je suis aller"
        if let Some(m) = find_pattern_in_text(&lower, &map, "suis aller") {
            // On veut souligner seulement "aller", pas "suis aller"
            // Trouver "aller" dans la sous-chaîne
            let aller_offset_in_lower = lower.find("suis aller").unwrap() + "suis ".len();
            let aller_end_in_lower = aller_offset_in_lower + "aller".len();
            let orig_start = map[aller_offset_in_lower];
            let orig_end = map[aller_end_in_lower];
            corrections.push(Correction {
                start: orig_start,
                end: orig_end,
                original: text[orig_start..orig_end].to_string(),
                suggestions: vec!["allé".to_string(), "allée".to_string()],
                explanation: "Après l'auxiliaire « être », on utilise le participe passé « allé/allée » et non l'infinitif « aller ».".to_string(),
                correction_type: CorrectionType::Conjugation,
                confidence: 0.95,
            });
            let _ = m; // utilisé pour la détection
        }

        // Règle : confusion er/é après auxiliaires
        for aux in &["ai", "as", "a", "avons", "avez", "ont"] {
            let patterns = vec![
                ("manger", "mangé"), ("parler", "parlé"), ("donner", "donné"),
                ("trouver", "trouvé"), ("passer", "passé"), ("demander", "demandé"),
                ("regarder", "regardé"), ("commencer", "commencé"), ("jouer", "joué"),
                ("arriver", "arrivé"), ("essayer", "essayé"), ("travailler", "travaillé"),
                ("utiliser", "utilisé"), ("chercher", "cherché"), ("changer", "changé"),
                ("oublier", "oublié"),
            ];

            for (infinitive, participle) in &patterns {
                let pattern = format!("{} {}", aux, infinitive);
                if let Some(_) = find_pattern_in_text(&lower, &map, &pattern) {
                    // Souligner seulement l'infinitif, pas l'auxiliaire
                    let full_pos = lower.find(&pattern).unwrap();
                    let inf_start_lower = full_pos + aux.len() + 1;
                    let inf_end_lower = inf_start_lower + infinitive.len();
                    let orig_start = map[inf_start_lower];
                    let orig_end = map[inf_end_lower];
                    corrections.push(Correction {
                        start: orig_start,
                        end: orig_end,
                        original: text[orig_start..orig_end].to_string(),
                        suggestions: vec![participle.to_string()],
                        explanation: format!(
                            "Après l'auxiliaire « {} », on utilise le participe passé « {} » et non l'infinitif « {} ».",
                            aux, participle, infinitive
                        ),
                        correction_type: CorrectionType::Conjugation,
                        confidence: 0.9,
                    });
                }
            }

            // Règle : confusion conjugaison/participe passé après auxiliaire avoir
            let conj_patterns: Vec<(&str, &str, &str)> = vec![
                ("fais", "fait", "faire"),
                ("dis", "dit", "dire"),
                ("\u{00e9}cris", "\u{00e9}crit", "\u{00e9}crire"),
                ("prends", "pris", "prendre"),
                ("apprends", "appris", "apprendre"),
                ("comprends", "compris", "comprendre"),
                ("mets", "mis", "mettre"),
                ("permets", "permis", "permettre"),
                ("promets", "promis", "promettre"),
                ("conduis", "conduit", "conduire"),
                ("construis", "construit", "construire"),
                ("produis", "produit", "produire"),
                ("traduis", "traduit", "traduire"),
                ("peins", "peint", "peindre"),
                ("joins", "joint", "joindre"),
                ("crains", "craint", "craindre"),
                ("plains", "plaint", "plaindre"),
            ];

            for (wrong, correct, infinitive) in &conj_patterns {
                let pattern = format!("{} {}", aux, wrong);
                if let Some(_) = find_pattern_in_text(&lower, &map, &pattern) {
                    let full_pos = lower.find(&pattern).unwrap();
                    let wrong_start_lower = full_pos + aux.len() + 1;
                    let wrong_end_lower = wrong_start_lower + wrong.len();

                    // Vérifier que c'est un mot complet
                    let after_ok = wrong_end_lower >= lower.len()
                        || !lower.as_bytes().get(wrong_end_lower).map_or(false, |b| b.is_ascii_alphabetic())
                        && !lower[wrong_end_lower..].starts_with(|c: char| c.is_alphabetic());

                    if after_ok {
                        let orig_start = map[wrong_start_lower];
                        let orig_end = map[wrong_end_lower];
                        corrections.push(Correction {
                            start: orig_start,
                            end: orig_end,
                            original: text[orig_start..orig_end].to_string(),
                            suggestions: vec![correct.to_string()],
                            explanation: format!(
                                "Après l'auxiliaire « {} », on utilise le participe passé « {} » du verbe « {} », pas la forme conjuguée « {} ».",
                                aux, correct, infinitive, wrong
                            ),
                            correction_type: CorrectionType::Conjugation,
                            confidence: 0.95,
                        });
                    }
                }
            }
        }

        corrections
    }

    /// Vérifie la majuscule en début de phrase
    fn check_capitalization(&self, text: &str) -> Vec<Correction> {
        let mut corrections = Vec::new();

        // Vérifier la majuscule après . ! ? suivi d'un espace
        let chars: Vec<char> = text.chars().collect();
        let mut byte_offset = 0;
        let mut expect_capital = true; // début de texte

        for (i, &c) in chars.iter().enumerate() {
            let char_len = c.len_utf8();

            if expect_capital && c.is_alphabetic() && c.is_lowercase() {
                let upper: String = c.to_uppercase().collect();
                corrections.push(Correction {
                    start: byte_offset,
                    end: byte_offset + char_len,
                    original: c.to_string(),
                    suggestions: vec![upper],
                    explanation: "Une phrase doit commencer par une majuscule.".to_string(),
                    correction_type: CorrectionType::Typography,
                    confidence: 0.9,
                });
                expect_capital = false;
            } else if c.is_alphabetic() {
                expect_capital = false;
            }

            if matches!(c, '.' | '!' | '?') {
                // Vérifier que le prochain caractère non-espace est une lettre
                if i + 1 < chars.len() {
                    expect_capital = true;
                }
            }

            if c == ' ' || c == '\n' || c == '\r' {
                // Garder expect_capital tel quel
            }

            byte_offset += char_len;
        }

        corrections
    }

    /// Extrait les positions des mots dans le texte
    fn word_positions<'a>(&self, text: &'a str) -> Vec<(usize, &'a str)> {
        let mut positions = Vec::new();
        let mut start = None;

        for (i, c) in text.char_indices() {
            if c.is_alphanumeric() || c == '\'' || c == '\u{2019}' || c == '-' || c == 'é' || c == 'è' || c == 'ê' || c == 'à' || c == 'ù' || c == 'â' || c == 'î' || c == 'ô' || c == 'û' || c == 'ë' || c == 'ï' || c == 'ü' || c == 'ÿ' || c == 'ç' || c == 'œ' || c == 'æ' {
                if start.is_none() {
                    start = Some(i);
                }
            } else if let Some(s) = start {
                positions.push((s, &text[s..i]));
                start = None;
            }
        }

        if let Some(s) = start {
            positions.push((s, &text[s..]));
        }

        positions
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_double_spaces() {
        let rules = GrammarRules::new();
        let corrections = rules.check_double_spaces("Bonjour  monde");
        assert_eq!(corrections.len(), 1);
    }

    #[test]
    fn test_repeated_words() {
        let rules = GrammarRules::new();
        let corrections = rules.check_repeated_words("le le chat");
        assert_eq!(corrections.len(), 1);
    }

    #[test]
    fn test_comme_meme() {
        let rules = GrammarRules::new();
        let corrections = rules.check_common_grammar("il est comme même gentil");
        assert!(!corrections.is_empty());
        assert!(corrections[0].suggestions.contains(&"quand même".to_string()));
    }

    #[test]
    fn test_capitalization() {
        let rules = GrammarRules::new();
        let corrections = rules.check_capitalization("bonjour");
        assert_eq!(corrections.len(), 1);
    }
}
