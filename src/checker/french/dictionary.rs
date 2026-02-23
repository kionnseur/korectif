use std::collections::HashSet;
use std::path::Path;
use log::{info, warn};

/// Charge un dictionnaire depuis un fichier texte (un mot par ligne).
/// Filtre les entrées invalides (phonétique IPA, symboles, trop courts).
pub fn load_dictionary(path: &Path) -> HashSet<String> {
    let content = match std::fs::read_to_string(path) {
        Ok(c) => c,
        Err(e) => {
            warn!(
                "Impossible de charger le dictionnaire depuis {:?}: {}",
                path, e
            );
            return HashSet::new();
        }
    };

    let mut set = HashSet::with_capacity(400_000);

    for line in content.lines() {
        let word = line.trim();

        // Ignorer les lignes vides
        if word.is_empty() {
            continue;
        }

        // Ignorer les transcriptions phonétiques (IPA : commencent par /)
        if word.starts_with('/') {
            continue;
        }

        // Ignorer les entrées entre guillemets (expressions anglaises, etc.)
        if word.starts_with('"') || word.starts_with('\u{201C}') {
            continue;
        }

        // Ignorer les mots d'un seul caractère
        if word.chars().count() < 2 {
            continue;
        }

        // Vérifier que le mot ne contient que des caractères alphabétiques valides
        // (lettres, apostrophe, tiret, espace pour les mots composés)
        let is_valid = word.chars().all(|c| {
            c.is_alphabetic() || c == '\'' || c == '\u{2019}' || c == '-' || c == ' '
        });

        if !is_valid {
            continue;
        }

        // Stocker en minuscules pour la recherche insensible à la casse
        set.insert(word.to_lowercase());
    }

    info!(
        "Dictionnaire chargé depuis {:?}: {} mots",
        path,
        set.len()
    );

    set
}

/// Charge le dictionnaire français depuis l'emplacement par défaut.
/// Cherche dans plusieurs emplacements possibles (local et Docker).
pub fn load_french_dictionary() -> HashSet<String> {
    let candidates = [
        "data/dictionaries/fr.txt",
        "./data/dictionaries/fr.txt",
        "/app/data/dictionaries/fr.txt", // Docker
    ];

    for candidate in &candidates {
        let path = Path::new(candidate);
        if path.exists() {
            return load_dictionary(path);
        }
    }

    warn!("Aucun fichier dictionnaire francais trouve");
    warn!("   Lancez le script de setup : ./setup.ps1 (Windows) ou ./setup.sh (Linux)");
    warn!("   Emplacements cherchés : {:?}", candidates);
    HashSet::new()
}
