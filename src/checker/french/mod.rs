mod dictionary;
mod rules;
mod common_mistakes;

use std::collections::{HashSet, HashMap};
use super::language::Language;
use super::{Correction, CorrectionType};
use dictionary::load_french_dictionary;
use rules::GrammarRules;
use common_mistakes::{load_french_mistakes, MistakeEntry};

/// Implémentation du correcteur pour la langue française
pub struct French {
    dictionary: HashSet<String>,
    /// Dictionnaire indexé par longueur de mot (nombre de caractères) pour recherche rapide
    dict_by_len: HashMap<usize, Vec<String>>,
    mistakes: HashMap<String, MistakeEntry>,
    grammar_rules: GrammarRules,
}

impl French {
    pub fn new() -> Self {
        let dictionary = load_french_dictionary();
        let mistakes = load_french_mistakes();

        // Pré-indexer le dictionnaire par longueur de mot
        let mut dict_by_len: HashMap<usize, Vec<String>> = HashMap::new();
        for word in &dictionary {
            let char_len = word.chars().count();
            dict_by_len.entry(char_len).or_default().push(word.clone());
        }

        log::info!(
            "🇫🇷 Français initialisé : {} mots, {} erreurs courantes",
            dictionary.len(),
            mistakes.len()
        );
        French {
            dictionary,
            dict_by_len,
            mistakes,
            grammar_rules: GrammarRules::new(),
        }
    }

    /// Calcule la distance de Levenshtein entre deux mots avec early termination
    fn levenshtein_bounded(a: &[char], b: &[char], max_dist: usize) -> Option<usize> {
        let a_len = a.len();
        let b_len = b.len();

        if a_len == 0 { return if b_len <= max_dist { Some(b_len) } else { None }; }
        if b_len == 0 { return if a_len <= max_dist { Some(a_len) } else { None }; }

        // Différence de longueur trop grande → pas la peine de calculer
        let len_diff = if a_len > b_len { a_len - b_len } else { b_len - a_len };
        if len_diff > max_dist {
            return None;
        }

        // Utiliser seulement 2 lignes au lieu de la matrice complète
        let mut prev = vec![0usize; b_len + 1];
        let mut curr = vec![0usize; b_len + 1];
        // Pour Damerau (transposition), on garde aussi la ligne d'avant-avant
        let mut pprev = vec![0usize; b_len + 1];

        for j in 0..=b_len { prev[j] = j; }

        for i in 1..=a_len {
            curr[0] = i;
            let mut row_min = curr[0];

            for j in 1..=b_len {
                let cost = if a[i - 1] == b[j - 1] { 0 } else { 1 };
                curr[j] = std::cmp::min(
                    std::cmp::min(
                        prev[j] + 1,      // suppression
                        curr[j - 1] + 1,  // insertion
                    ),
                    prev[j - 1] + cost,   // substitution
                );

                // Transposition (Damerau-Levenshtein)
                if i > 1 && j > 1
                    && a[i - 1] == b[j - 2]
                    && a[i - 2] == b[j - 1]
                {
                    curr[j] = std::cmp::min(curr[j], pprev[j - 2] + cost);
                }

                if curr[j] < row_min {
                    row_min = curr[j];
                }
            }

            // Early termination : si le minimum de la ligne dépasse max_dist, on arrête
            if row_min > max_dist {
                return None;
            }

            std::mem::swap(&mut pprev, &mut prev);
            std::mem::swap(&mut prev, &mut curr);
        }

        let result = prev[b_len];
        if result <= max_dist { Some(result) } else { None }
    }

    /// Normalise un mot pour la comparaison (minuscules + apostrophes droites)
    fn normalize(word: &str) -> String {
        word.to_lowercase().replace('\u{2019}', "'")
    }

    /// Trouve la position (byte offset) d'un mot dans le texte
    fn find_word_positions(text: &str) -> Vec<(usize, usize, String)> {
        let mut positions = Vec::new();
        let mut start = None;

        for (i, c) in text.char_indices() {
            if c.is_alphanumeric() || c == '\'' || c == '\u{2019}' || c == '-' {
                if start.is_none() {
                    start = Some(i);
                }
            } else if let Some(s) = start {
                let word = &text[s..i];
                // Nettoyage des apostrophes en début/fin
                let clean = word.trim_matches(|c: char| c == '\'' || c == '\u{2019}' || c == '-');
                if !clean.is_empty() {
                    positions.push((s, i, word.to_string()));
                }
                start = None;
            }
        }

        // Dernier mot
        if let Some(s) = start {
            let word = &text[s..];
            let clean = word.trim_matches(|c: char| c == '\'' || c == '\u{2019}' || c == '-');
            if !clean.is_empty() {
                positions.push((s, text.len(), word.to_string()));
            }
        }

        positions
    }

    /// Sépare les mots avec apostrophe (l'homme -> l', homme)
    fn split_apostrophe(word: &str) -> Vec<String> {
        // Chercher la première apostrophe (droite ou typographique)
        for (i, c) in word.char_indices() {
            if c == '\'' || c == '\u{2019}' {
                let end_byte = i + c.len_utf8();
                let before = &word[..end_byte];
                let after = &word[end_byte..];
                if !after.is_empty() {
                    return vec![before.to_string(), after.to_string()];
                }
                break;
            }
        }
        vec![word.to_string()]
    }

    /// Vérifie si un mot est un nombre
    fn is_number(word: &str) -> bool {
        word.chars().all(|c| c.is_ascii_digit() || c == ',' || c == '.')
    }

    /// Vérifie si c'est un article élidé ou préfixe courant
    fn is_elision(word: &str) -> bool {
        // Normaliser les apostrophes typographiques pour la comparaison
        let lower = word.to_lowercase().replace('\u{2019}', "'");
        matches!(
            lower.as_str(),
            "l'" | "d'" | "j'" | "n'" | "m'" | "t'" | "s'" | "c'" | "qu'" | "jusqu'"
            | "lorsqu'" | "puisqu'" | "quoiqu'"
        )
    }

    /// Mots grammaticaux courants qui peuvent manquer dans certains dictionnaires
    fn is_common_word(word: &str) -> bool {
        matches!(
            word,
            "au" | "aux" | "du" | "des" | "le" | "la" | "les" | "un" | "une"
            | "de" | "en" | "et" | "ou" | "il" | "je" | "tu" | "on" | "ce"
            | "se" | "ne" | "me" | "te" | "si" | "ni" | "ma" | "ta" | "sa"
            | "mon" | "ton" | "son" | "nos" | "vos" | "mes" | "tes" | "ses"
            | "que" | "qui" | "dont" | "où" | "car" | "mais" | "donc" | "or"
            | "puis" | "pas" | "plus" | "très" | "bien" | "tout" | "tous"
            | "toute" | "toutes" | "leur" | "leurs" | "dans" | "sur" | "sous"
            | "avec" | "pour" | "par" | "sans" | "chez" | "vers" | "entre"
            | "cette" | "ces" | "cet" | "est" | "sont" | "ont" | "été"
            | "ai" | "as" | "avons" | "avez" | "suis" | "es" | "sommes" | "êtes"
            | "était" | "étaient" | "sera" | "seront" | "fait" | "faire"
            | "peut" | "veut" | "doit" | "dit" | "mis" | "pris" | "vu"
            | "eu" | "su" | "pu" | "lu" | "bu" | "nu" | "dû"
            | "y" | "ça" | "ci" | "là"
        )
    }
}

impl Language for French {
    fn name(&self) -> &str {
        "Français"
    }

    fn code(&self) -> &str {
        "fr"
    }

    fn is_word_valid(&self, word: &str) -> bool {
        let normalized = Self::normalize(word);

        // Les nombres sont valides
        if Self::is_number(&normalized) {
            return true;
        }

        // Les élisions sont valides
        if Self::is_elision(&normalized) {
            return true;
        }

        // Mots grammaticaux courants toujours valides
        if Self::is_common_word(&normalized) {
            return true;
        }

        // Mots avec apostrophes : vérifier les parties
        let parts = Self::split_apostrophe(&normalized);
        if parts.len() > 1 {
            return parts.iter().all(|p| {
                Self::is_elision(p) || self.dictionary.contains(p.as_str())
            });
        }

        // Mots composés avec trait d'union
        if normalized.contains('-') {
            return normalized
                .split('-')
                .all(|part| !part.is_empty() && self.dictionary.contains(part));
        }

        self.dictionary.contains(normalized.as_str())
    }

    fn suggest(&self, word: &str, max_suggestions: usize) -> Vec<String> {
        let normalized = Self::normalize(word);

        // D'abord vérifier les erreurs courantes connues
        if let Some(entry) = self.mistakes.get(normalized.as_str()) {
            return vec![entry.correct.clone()];
        }

        // Chercher les mots proches par distance de Levenshtein
        let max_dist = match normalized.chars().count() {
            0..=3 => 1,
            4..=6 => 2,
            _ => 3,
        };

        let norm_chars: Vec<char> = normalized.chars().collect();
        let norm_len = norm_chars.len();

        // Ne chercher que parmi les mots de longueur compatible (±max_dist)
        let min_len = norm_len.saturating_sub(max_dist);
        let max_len = norm_len + max_dist;

        let mut candidates: Vec<(String, usize)> = Vec::new();

        for len in min_len..=max_len {
            if let Some(words) = self.dict_by_len.get(&len) {
                for dict_word in words {
                    let dict_chars: Vec<char> = dict_word.chars().collect();
                    if let Some(dist) = Self::levenshtein_bounded(&norm_chars, &dict_chars, max_dist) {
                        if dist > 0 {
                            candidates.push((dict_word.clone(), dist));
                        }
                    }
                }
            }
        }

        // Trier par distance puis alphabétiquement
        candidates.sort_by(|a, b| a.1.cmp(&b.1).then(a.0.cmp(&b.0)));
        candidates.truncate(max_suggestions);

        // Préserver la casse du mot original
        candidates
            .into_iter()
            .map(|(suggestion, _)| {
                if word.chars().next().map_or(false, |c| c.is_uppercase()) {
                    let mut chars = suggestion.chars();
                    match chars.next() {
                        Some(first) => first.to_uppercase().to_string() + chars.as_str(),
                        None => suggestion,
                    }
                } else {
                    suggestion
                }
            })
            .collect()
    }

    fn check_spelling(&self, text: &str) -> Vec<Correction> {
        let mut corrections = Vec::new();
        let positions = Self::find_word_positions(text);

        for (start, end, word) in positions {
            // Ignorer les mots d'un seul caractère (sauf erreurs évidentes)
            if word.len() <= 1 {
                continue;
            }

            let normalized = Self::normalize(&word);

            // Vérifier d'abord les erreurs courantes
            if let Some(entry) = self.mistakes.get(normalized.as_str()) {
                corrections.push(Correction {
                    start,
                    end,
                    original: word.clone(),
                    suggestions: vec![entry.correct.clone()],
                    explanation: entry.explanation.clone(),
                    correction_type: CorrectionType::CommonMistake,
                    confidence: 0.95,
                });
                continue;
            }

            if !self.is_word_valid(&word) {
                let suggestions = self.suggest(&word, 5);

                let explanation = if suggestions.is_empty() {
                    format!("« {} » ne semble pas être un mot français valide.", word)
                } else {
                    format!(
                        "« {} » n'est pas reconnu. Vouliez-vous écrire « {} » ?",
                        word,
                        suggestions[0]
                    )
                };

                corrections.push(Correction {
                    start,
                    end,
                    original: word,
                    suggestions,
                    explanation,
                    correction_type: CorrectionType::Spelling,
                    confidence: 0.8,
                });
            }
        }

        corrections
    }

    fn check_grammar(&self, text: &str) -> Vec<Correction> {
        self.grammar_rules.check(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_valid_words() {
        let fr = French::new();
        assert!(fr.is_word_valid("bonjour"));
        assert!(fr.is_word_valid("Bonjour"));
        assert!(fr.is_word_valid("maison"));
    }

    #[test]
    fn test_invalid_words() {
        let fr = French::new();
        assert!(!fr.is_word_valid("bonjourr"));
        assert!(!fr.is_word_valid("maisn"));
    }

    #[test]
    fn test_suggestions() {
        let fr = French::new();
        let suggestions = fr.suggest("bonour", 3);
        assert!(!suggestions.is_empty());
        assert!(suggestions.contains(&"bonjour".to_string()));
    }

    #[test]
    fn test_common_mistakes() {
        let fr = French::new();
        let corrections = fr.check_spelling("Je suis aller au magasin");
        assert!(!corrections.is_empty());
    }

    #[test]
    fn test_levenshtein() {
        let chat: Vec<char> = "chat".chars().collect();
        let chats: Vec<char> = "chats".chars().collect();
        let maison: Vec<char> = "maison".chars().collect();
        let raison: Vec<char> = "raison".chars().collect();
        let empty: Vec<char> = "".chars().collect();
        let test: Vec<char> = "test".chars().collect();

        assert_eq!(French::levenshtein_bounded(&chat, &chats, 3), Some(1));
        assert_eq!(French::levenshtein_bounded(&maison, &raison, 3), Some(1));
        assert_eq!(French::levenshtein_bounded(&empty, &test, 5), Some(4));
    }

    #[test]
    fn test_curly_apostrophe() {
        let fr = French::new();
        // Avec apostrophe droite
        assert!(fr.is_word_valid("j'avais"));
        assert!(fr.is_word_valid("l'homme"));
        // Avec apostrophe typographique
        assert!(fr.is_word_valid("j\u{2019}avais"));
        assert!(fr.is_word_valid("l\u{2019}homme"));
    }

    #[test]
    fn test_split_apostrophe_curly() {
        // Apostrophe droite
        let parts = French::split_apostrophe("l'homme");
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0], "l'");
        assert_eq!(parts[1], "homme");
        // Apostrophe typographique
        let parts2 = French::split_apostrophe("j\u{2019}avais");
        assert_eq!(parts2.len(), 2);
        assert_eq!(parts2[1], "avais");
    }
}
