use std::collections::HashMap;
use std::path::Path;
use log::{info, warn};

/// Une erreur courante avec sa correction et son explication
#[derive(Debug, Clone)]
pub struct MistakeEntry {
    pub correct: String,
    pub explanation: String,
}

/// Charge les erreurs courantes depuis un fichier CSV.
/// Format attendu : erreur;correction;explication
pub fn load_mistakes(path: &Path) -> HashMap<String, MistakeEntry> {
    let content = match std::fs::read_to_string(path) {
        Ok(c) => c,
        Err(e) => {
            warn!(
                "Impossible de charger les erreurs courantes depuis {:?}: {}",
                path, e
            );
            return HashMap::new();
        }
    };

    let mut map = HashMap::new();

    for line in content.lines() {
        let line = line.trim();

        // Ignorer les lignes vides et les commentaires
        if line.is_empty() || line.starts_with('#') {
            continue;
        }

        // Format : erreur;correction;explication
        let parts: Vec<&str> = line.splitn(3, ';').collect();
        if parts.len() >= 2 {
            let mistake = parts[0].trim().to_lowercase();
            let correct = parts[1].trim().to_string();
            let explanation = if parts.len() >= 3 {
                parts[2].trim().to_string()
            } else {
                format!("« {} » est une faute courante. La forme correcte est « {} ».", mistake, correct)
            };

            // Ignorer les entrées où l'erreur = la correction (faux positifs)
            if mistake == correct.to_lowercase() {
                continue;
            }

            map.insert(mistake, MistakeEntry {
                correct,
                explanation,
            });
        }
    }

    info!(
        "Erreurs courantes chargées depuis {:?}: {} entrées",
        path,
        map.len()
    );

    map
}

/// Charge les erreurs courantes françaises depuis l'emplacement par défaut
pub fn load_french_mistakes() -> HashMap<String, MistakeEntry> {
    let candidates = [
        "data/mistakes/fr.csv",
        "./data/mistakes/fr.csv",
        "/app/data/mistakes/fr.csv", // Docker
    ];

    for candidate in &candidates {
        let path = Path::new(candidate);
        if path.exists() {
            return load_mistakes(path);
        }
    }

    warn!("Aucun fichier d'erreurs courantes trouve");
    warn!("   Lancez le script de setup : ./setup.ps1 (Windows) ou ./setup.sh (Linux)");
    HashMap::new()
}
