use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use log::{info, warn};
#[cfg(feature = "redis-store")]
use log::debug;

/// Limites de propositions
const MAX_PROPOSALS_PER_DAY: usize = 50;
const MAX_TOTAL_WORDS: usize = 300;
#[cfg(feature = "redis-store")]
const REDIS_KEY: &str = "korectif:words";

/// État d'un mot proposé
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum WordStatus {
    Pending,
    Approved,
    Rejected,
    Blacklisted,
}

/// Un mot proposé avec ses métadonnées
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProposedWord {
    pub word: String,
    pub status: WordStatus,
    pub proposed_at: String,
    pub reviewed_at: Option<String>,
}

/// Données persistées
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct WordStoreData {
    pub words: Vec<ProposedWord>,
    /// Compteur de propositions par jour (clé = "YYYY-MM-DD")
    pub daily_counts: HashMap<String, usize>,
}

/// Le magasin de mots thread-safe
pub struct WordStore {
    data: Mutex<WordStoreData>,
    file_path: PathBuf,
    #[cfg(feature = "redis-store")]
    redis_client: Option<redis::Client>,
    #[cfg(not(feature = "redis-store"))]
    _redis_url: Option<String>,
}

impl WordStore {
    pub fn new() -> Self {
        let file_path = Self::find_file_path();
        let data = Self::load_from_file(&file_path);

        WordStore {
            data: Mutex::new(data),
            file_path,
            #[cfg(feature = "redis-store")]
            redis_client: None,
            #[cfg(not(feature = "redis-store"))]
            _redis_url: None,
        }
    }

    pub fn new_with_redis(redis_url: &str) -> Self {
        let file_path = Self::find_file_path();

        // Essayer de charger depuis Redis d'abord, sinon depuis le fichier
        #[cfg(feature = "redis-store")]
        {
            let client = match redis::Client::open(redis_url) {
                Ok(c) => {
                    info!("Client Redis cree");
                    Some(c)
                }
                Err(e) => {
                    warn!("Impossible de se connecter à Redis : {}", e);
                    None
                }
            };

            let data = if let Some(ref c) = client {
                Self::load_from_redis(c).unwrap_or_else(|| Self::load_from_file(&file_path))
            } else {
                Self::load_from_file(&file_path)
            };

            WordStore {
                data: Mutex::new(data),
                file_path,
                redis_client: client,
            }
        }

        #[cfg(not(feature = "redis-store"))]
        {
            warn!("Redis demandé mais la feature 'redis-store' n'est pas activée. Utilisation du fichier JSON.");
            let data = Self::load_from_file(&file_path);
            WordStore {
                data: Mutex::new(data),
                file_path,
                _redis_url: Some(redis_url.to_string()),
            }
        }
    }

    fn find_file_path() -> PathBuf {
        let candidates = [
            "data/words.json",
            "./data/words.json",
            "/app/data/words.json",
        ];

        candidates
            .iter()
            .find(|p| {
                let path = PathBuf::from(p);
                path.parent().map_or(false, |d| d.exists())
            })
            .map(|p| PathBuf::from(p))
            .unwrap_or_else(|| PathBuf::from("data/words.json"))
    }

    fn load_from_file(file_path: &PathBuf) -> WordStoreData {
        if file_path.exists() {
            match fs::read_to_string(file_path) {
                Ok(content) => {
                    match serde_json::from_str::<WordStoreData>(&content) {
                        Ok(d) => {
                            info!("Mots charges depuis {:?}: {} entrees", file_path, d.words.len());
                            d
                        }
                        Err(e) => {
                            warn!("Erreur de parsing {:?}: {}", file_path, e);
                            WordStoreData::default()
                        }
                    }
                }
                Err(e) => {
                    warn!("Impossible de lire {:?}: {}", file_path, e);
                    WordStoreData::default()
                }
            }
        } else {
            info!("Nouveau magasin de mots (fichier {:?})", file_path);
            WordStoreData::default()
        }
    }

    #[cfg(feature = "redis-store")]
    fn load_from_redis(client: &redis::Client) -> Option<WordStoreData> {
        use redis::Commands;
        let mut conn = client.get_connection().ok()?;
        let json: String = conn.get(REDIS_KEY).ok()?;
        match serde_json::from_str::<WordStoreData>(&json) {
            Ok(d) => {
                info!("Mots charges depuis Redis: {} entrees", d.words.len());
                Some(d)
            }
            Err(e) => {
                warn!("Erreur de parsing Redis : {}", e);
                None
            }
        }
    }

    fn save(&self, data: &WordStoreData) {
        if let Ok(json) = serde_json::to_string_pretty(data) {
            // Sauvegarder dans le fichier JSON
            if let Err(e) = fs::write(&self.file_path, &json) {
                warn!("Impossible de sauvegarder {:?}: {}", self.file_path, e);
            }

            // Sauvegarder dans Redis si disponible
            #[cfg(feature = "redis-store")]
            if let Some(ref client) = self.redis_client {
                use redis::Commands;
                if let Ok(mut conn) = client.get_connection() {
                    let _: Result<(), _> = conn.set(REDIS_KEY, &json);
                    debug!("Sauvegarde dans Redis");
                }
            }
        }
    }

    fn today() -> String {
        // Simple date sans dépendance (format YYYY-MM-DD)
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let days = now / 86400;
        let y = 1970 + (days * 400 / 146097);
        // Approximation suffisante pour un compteur journalier
        format!("{}-{:03}", y, days % 365)
    }

    /// Proposer un nouveau mot
    pub fn propose(&self, word: &str) -> Result<String, String> {
        let word_lower = word.trim().to_lowercase();

        if word_lower.is_empty() || word_lower.len() < 2 {
            return Err("Le mot est trop court.".to_string());
        }

        // Vérifier les caractères valides
        if !word_lower.chars().all(|c| c.is_alphabetic() || c == '-' || c == '\'') {
            return Err("Le mot contient des caractères invalides.".to_string());
        }

        let mut data = self.data.lock().unwrap();

        // Vérifier le nombre total de mots uniques
        let unique_count = data.words.iter()
            .filter(|w| w.status != WordStatus::Rejected)
            .count();
        if unique_count >= MAX_TOTAL_WORDS {
            return Err(format!("Limite de {} mots atteinte.", MAX_TOTAL_WORDS));
        }

        // Vérifier la limite journalière
        let today = Self::today();
        let today_count = data.daily_counts.get(&today).copied().unwrap_or(0);
        if today_count >= MAX_PROPOSALS_PER_DAY {
            return Err(format!("Limite de {} propositions par jour atteinte.", MAX_PROPOSALS_PER_DAY));
        }

        // Vérifier si le mot existe déjà
        if let Some(existing) = data.words.iter().find(|w| w.word == word_lower) {
            return match existing.status {
                WordStatus::Blacklisted => Err("Ce mot est dans la liste noire.".to_string()),
                WordStatus::Pending => Err("Ce mot est déjà en attente de validation.".to_string()),
                WordStatus::Approved => Err("Ce mot est déjà dans le dictionnaire.".to_string()),
                WordStatus::Rejected => Err("Ce mot a déjà été refusé.".to_string()),
            };
        }

        data.words.push(ProposedWord {
            word: word_lower.clone(),
            status: WordStatus::Pending,
            proposed_at: today.clone(),
            reviewed_at: None,
        });

        *data.daily_counts.entry(today).or_insert(0) += 1;

        self.save(&data);
        Ok(format!("« {} » proposé avec succès.", word_lower))
    }

    /// Approuver un mot
    pub fn approve(&self, word: &str) -> Result<String, String> {
        let word_lower = word.trim().to_lowercase();
        let mut data = self.data.lock().unwrap();

        if let Some(entry) = data.words.iter_mut().find(|w| w.word == word_lower) {
            entry.status = WordStatus::Approved;
            entry.reviewed_at = Some(Self::today());
            self.save(&data);
            Ok(format!("« {} » approuvé.", word_lower))
        } else {
            Err("Mot non trouvé.".to_string())
        }
    }

    /// Rejeter un mot
    pub fn reject(&self, word: &str) -> Result<String, String> {
        let word_lower = word.trim().to_lowercase();
        let mut data = self.data.lock().unwrap();

        if let Some(entry) = data.words.iter_mut().find(|w| w.word == word_lower) {
            entry.status = WordStatus::Rejected;
            entry.reviewed_at = Some(Self::today());
            self.save(&data);
            Ok(format!("« {} » rejeté.", word_lower))
        } else {
            Err("Mot non trouvé.".to_string())
        }
    }

    /// Mettre un mot en liste noire
    pub fn blacklist(&self, word: &str) -> Result<String, String> {
        let word_lower = word.trim().to_lowercase();
        let mut data = self.data.lock().unwrap();

        if let Some(entry) = data.words.iter_mut().find(|w| w.word == word_lower) {
            entry.status = WordStatus::Blacklisted;
            entry.reviewed_at = Some(Self::today());
            self.save(&data);
            Ok(format!("« {} » ajouté à la liste noire.", word_lower))
        } else {
            // Créer une nouvelle entrée blacklistée
            data.words.push(ProposedWord {
                word: word_lower.clone(),
                status: WordStatus::Blacklisted,
                proposed_at: Self::today(),
                reviewed_at: Some(Self::today()),
            });
            self.save(&data);
            Ok(format!("« {} » ajouté à la liste noire.", word_lower))
        }
    }

    /// Retirer un mot de la liste noire (le remettre en pending ou le supprimer)
    pub fn unblacklist(&self, word: &str) -> Result<String, String> {
        let word_lower = word.trim().to_lowercase();
        let mut data = self.data.lock().unwrap();

        if let Some(entry) = data.words.iter_mut().find(|w| w.word == word_lower) {
            if entry.status != WordStatus::Blacklisted {
                return Err("Ce mot n'est pas dans la liste noire.".to_string());
            }
            // On le supprime tout simplement
            data.words.retain(|w| w.word != word_lower);
            self.save(&data);
            Ok(format!("« {} » retiré de la liste noire.", word_lower))
        } else {
            Err("Mot non trouvé.".to_string())
        }
    }

    /// Supprimer complètement un mot
    pub fn delete(&self, word: &str) -> Result<String, String> {
        let word_lower = word.trim().to_lowercase();
        let mut data = self.data.lock().unwrap();
        let before = data.words.len();
        data.words.retain(|w| w.word != word_lower);
        if data.words.len() < before {
            self.save(&data);
            Ok(format!("« {} » supprimé.", word_lower))
        } else {
            Err("Mot non trouvé.".to_string())
        }
    }

    /// Lister tous les mots
    pub fn list_all(&self) -> Vec<ProposedWord> {
        let data = self.data.lock().unwrap();
        data.words.clone()
    }

    /// Lister les mots par statut
    #[allow(dead_code)]
    pub fn list_by_status(&self, status: WordStatus) -> Vec<ProposedWord> {
        let data = self.data.lock().unwrap();
        data.words.iter()
            .filter(|w| w.status == status)
            .cloned()
            .collect()
    }

    /// Retourne l'ensemble des mots approuvés (pour le correcteur)
    pub fn approved_words(&self) -> HashSet<String> {
        let data = self.data.lock().unwrap();
        data.words.iter()
            .filter(|w| w.status == WordStatus::Approved || w.status == WordStatus::Pending)
            .map(|w| w.word.clone())
            .collect()
    }

    /// Statistiques
    pub fn stats(&self) -> serde_json::Value {
        let data = self.data.lock().unwrap();
        let today = Self::today();
        let today_count = data.daily_counts.get(&today).copied().unwrap_or(0);
        let pending = data.words.iter().filter(|w| w.status == WordStatus::Pending).count();
        let approved = data.words.iter().filter(|w| w.status == WordStatus::Approved).count();
        let rejected = data.words.iter().filter(|w| w.status == WordStatus::Rejected).count();
        let blacklisted = data.words.iter().filter(|w| w.status == WordStatus::Blacklisted).count();

        serde_json::json!({
            "total": data.words.len(),
            "pending": pending,
            "approved": approved,
            "rejected": rejected,
            "blacklisted": blacklisted,
            "today_proposals": today_count,
            "max_daily": MAX_PROPOSALS_PER_DAY,
            "max_total": MAX_TOTAL_WORDS
        })
    }
}
