use actix_web::{web, HttpRequest, HttpResponse, post, get};
use serde::{Deserialize, Serialize};
use crate::checker::{SpellChecker, CheckRequest, CheckResponse};
use crate::word_store::WordStore;
use std::sync::{Arc, Mutex};
use lru::LruCache;
use std::num::NonZeroUsize;

/// Limite de taille du texte (caractères)
const MAX_TEXT_LENGTH: usize = 10_000;
/// Taille du cache LRU
const CACHE_SIZE: usize = 256;

/// Données partagées de l'application
pub struct AppState {
    pub checker: SpellChecker,
    pub word_store: Arc<WordStore>,
    pub admin_user: String,
    pub admin_password: String,
    pub cache: Mutex<LruCache<String, CheckResponse>>,
}

impl AppState {
    pub fn new(
        checker: SpellChecker,
        word_store: Arc<WordStore>,
        admin_user: String,
        admin_password: String,
    ) -> Self {
        AppState {
            checker,
            word_store,
            admin_user,
            admin_password,
            cache: Mutex::new(LruCache::new(NonZeroUsize::new(CACHE_SIZE).unwrap())),
        }
    }
}

/// Informations sur une langue disponible
#[derive(Serialize)]
pub struct LanguageInfo {
    pub code: String,
    pub name: String,
}

/// Endpoint POST /api/check
/// Reçoit un texte et retourne les corrections
/// (utilisé via web::resource avec rate limiting)
pub async fn check_text_handler(
    data: web::Data<AppState>,
    body: web::Json<CheckRequest>,
) -> HttpResponse {
    // Limite de taille du texte
    if body.text.len() > MAX_TEXT_LENGTH {
        return HttpResponse::BadRequest().json(serde_json::json!({
            "error": format!("Le texte dépasse la limite de {} caractères.", MAX_TEXT_LENGTH)
        }));
    }

    // Normaliser les apostrophes typographiques (') en apostrophes droites (')
    let normalized_text = body.text.replace('\u{2019}', "'");
    let cache_key = format!("{}:{}", body.language, &normalized_text);

    // Vérifier le cache
    if let Ok(mut cache) = data.cache.lock() {
        if let Some(cached) = cache.get(&cache_key) {
            return HttpResponse::Ok().json(cached);
        }
    }

    let user_words = data.word_store.approved_words();
    let response = data.checker.check_with_user_words(&normalized_text, &body.language, &user_words);

    // Stocker dans le cache
    if let Ok(mut cache) = data.cache.lock() {
        cache.put(cache_key, response.clone());
    }

    HttpResponse::Ok().json(response)
}

/// Endpoint GET /api/languages
/// Liste les langues disponibles
#[get("/api/languages")]
pub async fn list_languages(data: web::Data<AppState>) -> HttpResponse {
    let languages: Vec<LanguageInfo> = data
        .checker
        .available_languages()
        .into_iter()
        .map(|(code, name)| LanguageInfo {
            code: code.to_string(),
            name: name.to_string(),
        })
        .collect();

    HttpResponse::Ok().json(languages)
}

/// Endpoint GET /api/health
/// Vérifie que le service est opérationnel
#[get("/api/health")]
pub async fn health_check() -> HttpResponse {
    HttpResponse::Ok().json(serde_json::json!({
        "status": "ok",
        "service": "korectif",
        "version": env!("CARGO_PKG_VERSION")
    }))
}

// ─── Endpoints gestion des mots ─────────────────────────────────────────

#[derive(Deserialize)]
pub struct WordRequest {
    pub word: String,
}

#[derive(Deserialize)]
pub struct WordActionRequest {
    pub word: String,
    pub action: String,
}

/// POST /api/words/propose — Proposer un mot
#[post("/api/words/propose")]
pub async fn propose_word(
    data: web::Data<AppState>,
    body: web::Json<WordRequest>,
) -> HttpResponse {
    match data.word_store.propose(&body.word) {
        Ok(msg) => HttpResponse::Ok().json(serde_json::json!({ "message": msg })),
        Err(err) => HttpResponse::BadRequest().json(serde_json::json!({ "error": err })),
    }
}

/// Vérifie les identifiants Basic Auth
fn check_admin_auth(req: &HttpRequest, data: &web::Data<AppState>) -> Result<(), HttpResponse> {
    let auth_header = req.headers().get("Authorization");
    match auth_header {
        Some(value) => {
            let header_str = value.to_str().unwrap_or("");
            if !header_str.starts_with("Basic ") {
                return Err(HttpResponse::Unauthorized()
                    .insert_header(("WWW-Authenticate", "Basic realm=\"Korectif Admin\""))
                    .json(serde_json::json!({ "error": "Authentification requise" })));
            }
            let decoded = match base64_decode(&header_str[6..]) {
                Some(d) => d,
                None => return Err(HttpResponse::Unauthorized()
                    .insert_header(("WWW-Authenticate", "Basic realm=\"Korectif Admin\""))
                    .json(serde_json::json!({ "error": "Identifiants invalides" }))),
            };
            let parts: Vec<&str> = decoded.splitn(2, ':').collect();
            if parts.len() != 2 || parts[0] != data.admin_user || parts[1] != data.admin_password {
                return Err(HttpResponse::Unauthorized()
                    .insert_header(("WWW-Authenticate", "Basic realm=\"Korectif Admin\""))
                    .json(serde_json::json!({ "error": "Identifiants incorrects" })));
            }
            Ok(())
        }
        None => Err(HttpResponse::Unauthorized()
            .insert_header(("WWW-Authenticate", "Basic realm=\"Korectif Admin\""))
            .json(serde_json::json!({ "error": "Authentification requise" }))),
    }
}

/// Décode un string Base64 (sans dépendance externe)
fn base64_decode(input: &str) -> Option<String> {
    let table = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let input = input.trim().as_bytes();
    let mut output = Vec::new();
    let mut buf: u32 = 0;
    let mut bits: u32 = 0;

    for &byte in input {
        if byte == b'=' { break; }
        let val = table.iter().position(|&b| b == byte)? as u32;
        buf = (buf << 6) | val;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            output.push((buf >> bits) as u8);
            buf &= (1 << bits) - 1;
        }
    }

    String::from_utf8(output).ok()
}

/// GET /api/words — Lister tous les mots (admin)
#[get("/api/words")]
pub async fn list_words(req: HttpRequest, data: web::Data<AppState>) -> HttpResponse {
    if let Err(resp) = check_admin_auth(&req, &data) {
        return resp;
    }
    let words = data.word_store.list_all();
    HttpResponse::Ok().json(words)
}

/// GET /api/words/stats — Statistiques (admin)
#[get("/api/words/stats")]
pub async fn word_stats(req: HttpRequest, data: web::Data<AppState>) -> HttpResponse {
    if let Err(resp) = check_admin_auth(&req, &data) {
        return resp;
    }
    HttpResponse::Ok().json(data.word_store.stats())
}

/// POST /api/words/action — Approuver, rejeter, blacklister, etc. (admin)
#[post("/api/words/action")]
pub async fn word_action(
    req: HttpRequest,
    data: web::Data<AppState>,
    body: web::Json<WordActionRequest>,
) -> HttpResponse {
    if let Err(resp) = check_admin_auth(&req, &data) {
        return resp;
    }
    let result = match body.action.as_str() {
        "approve" => data.word_store.approve(&body.word),
        "reject" => data.word_store.reject(&body.word),
        "blacklist" => data.word_store.blacklist(&body.word),
        "unblacklist" => data.word_store.unblacklist(&body.word),
        "delete" => data.word_store.delete(&body.word),
        _ => Err("Action inconnue. Utilisez: approve, reject, blacklist, unblacklist, delete".to_string()),
    };

    match result {
        Ok(msg) => HttpResponse::Ok().json(serde_json::json!({ "message": msg })),
        Err(err) => HttpResponse::BadRequest().json(serde_json::json!({ "error": err })),
    }
}
