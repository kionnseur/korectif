use serde::{Deserialize, Serialize};
use super::language::Language;

/// Type de correction détectée
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum CorrectionType {
    /// Faute d'orthographe
    Spelling,
    /// Faute de grammaire
    Grammar,
    /// Faute de typographie (espaces, ponctuation)
    Typography,
    /// Accord (genre, nombre)
    Agreement,
    /// Conjugaison
    Conjugation,
    /// Mot courant mal orthographié (erreur fréquente)
    CommonMistake,
}

/// Une correction suggérée
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Correction {
    /// Position de début dans le texte (en octets UTF-8)
    pub start: usize,
    /// Position de fin dans le texte (en octets UTF-8)
    pub end: usize,
    /// Le mot ou segment original erroné
    pub original: String,
    /// Les suggestions de remplacement (par ordre de pertinence)
    pub suggestions: Vec<String>,
    /// Explication de l'erreur en langage naturel
    pub explanation: String,
    /// Type de correction
    pub correction_type: CorrectionType,
    /// Niveau de confiance (0.0 à 1.0)
    pub confidence: f32,
}

/// Requête de vérification
#[derive(Debug, Deserialize)]
pub struct CheckRequest {
    pub text: String,
    #[serde(default = "default_language")]
    pub language: String,
}

fn default_language() -> String {
    "fr".to_string()
}

/// Réponse de vérification
#[derive(Debug, Clone, Serialize)]
pub struct CheckResponse {
    pub corrections: Vec<Correction>,
    pub language: String,
    pub text_length: usize,
    pub error_count: usize,
}

/// Le moteur de vérification orthographique
pub struct SpellChecker {
    languages: Vec<Box<dyn Language>>,
}

impl SpellChecker {
    pub fn new() -> Self {
        SpellChecker {
            languages: Vec::new(),
        }
    }

    /// Ajouter une langue au correcteur
    pub fn add_language(&mut self, lang: Box<dyn Language>) {
        self.languages.push(lang);
    }

    /// Obtenir une langue par son code
    pub fn get_language(&self, code: &str) -> Option<&dyn Language> {
        self.languages
            .iter()
            .find(|l| l.code() == code)
            .map(|l| l.as_ref())
    }

    /// Lister les langues disponibles
    pub fn available_languages(&self) -> Vec<(&str, &str)> {
        self.languages
            .iter()
            .map(|l| (l.code(), l.name()))
            .collect()
    }

    /// Vérifier un texte avec les mots utilisateur (proposés/approuvés)
    pub fn check_with_user_words(
        &self,
        text: &str,
        lang_code: &str,
        user_words: &std::collections::HashSet<String>,
    ) -> CheckResponse {
        let corrections = if let Some(lang) = self.get_language(lang_code) {
            let all = lang.check_all(text);
            // Filtrer les corrections pour les mots que l'utilisateur a ajoutés
            if user_words.is_empty() {
                all
            } else {
                all.into_iter()
                    .filter(|c| {
                        // Si c'est une erreur d'orthographe et que le mot est dans le dictionnaire utilisateur, on l'ignore
                        if c.correction_type == super::CorrectionType::Spelling {
                            !user_words.contains(&c.original.to_lowercase())
                        } else {
                            true
                        }
                    })
                    .collect()
            }
        } else {
            vec![]
        };

        let error_count = corrections.len();

        CheckResponse {
            corrections,
            language: lang_code.to_string(),
            text_length: text.len(),
            error_count,
        }
    }
}
