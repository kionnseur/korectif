use super::Correction;

/// Trait définissant l'interface pour chaque langue supportée.
/// Pour ajouter une nouvelle langue, il suffit d'implémenter ce trait.
pub trait Language: Send + Sync {
    /// Nom de la langue (ex: "Français", "English")
    fn name(&self) -> &str;

    /// Code ISO 639-1 (ex: "fr", "en")
    fn code(&self) -> &str;

    /// Vérifie si un mot est correctement orthographié
    fn is_word_valid(&self, word: &str) -> bool;

    /// Retourne des suggestions de correction pour un mot
    fn suggest(&self, word: &str, max_suggestions: usize) -> Vec<String>;

    /// Vérifie les règles de grammaire sur un texte complet
    /// Retourne les corrections détectées
    fn check_grammar(&self, text: &str) -> Vec<Correction>;

    /// Vérifie l'orthographe mot par mot
    fn check_spelling(&self, text: &str) -> Vec<Correction>;

    /// Vérifie tout (orthographe + grammaire)
    fn check_all(&self, text: &str) -> Vec<Correction> {
        let mut corrections = self.check_spelling(text);
        corrections.extend(self.check_grammar(text));
        // Trier par position
        corrections.sort_by_key(|c| c.start);
        // Dédupliquer : supprimer les corrections qui se chevauchent
        // (garder la première = priorité à l'orthographe/erreur courante)
        let mut deduped: Vec<Correction> = Vec::with_capacity(corrections.len());
        for c in corrections {
            let dominated = deduped.iter().any(|existing| {
                // Même position exacte
                (existing.start == c.start && existing.end == c.end)
                // Ou chevauchement
                || (c.start < existing.end && c.end > existing.start)
            });
            if !dominated {
                deduped.push(c);
            }
        }
        deduped
    }
}
