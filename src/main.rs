mod checker;
mod api;
mod word_store;
mod ws;

use actix_web::{App, HttpServer, web, middleware};
use actix_files as fs;
use api::AppState;
use checker::{SpellChecker, French};
use word_store::WordStore;
use log::info;
use std::sync::Arc;
use actix_governor::{Governor, GovernorConfigBuilder};

#[actix_web::main]
async fn main() -> std::io::Result<()> {
    // Charger le fichier .env (silencieux si absent)
    let _ = dotenvy::dotenv();

    // Lire la config
    let log_level = std::env::var("LOG_LEVEL").unwrap_or_else(|_| "info".to_string());
    let disable_request_log = std::env::var("DISABLE_REQUEST_LOG")
        .unwrap_or_default()
        .eq_ignore_ascii_case("true");
    let admin_user = std::env::var("ADMIN_USER").unwrap_or_else(|_| "admin".to_string());
    let admin_password = std::env::var("ADMIN_PASSWORD").unwrap_or_else(|_| "korectif2024".to_string());
    let redis_url = std::env::var("REDIS_URL").unwrap_or_default();

    // Initialiser le logger avec le niveau configuré
    env_logger::init_from_env(
        env_logger::Env::default().default_filter_or(&log_level)
    );

    // Créer le correcteur et ajouter le français
    let mut checker = SpellChecker::new();
    checker.add_language(Box::new(French::new()));

    // Créer le magasin de mots (Redis ou JSON)
    let word_store = if !redis_url.is_empty() {
        info!("Connexion Redis: {}", redis_url);
        Arc::new(WordStore::new_with_redis(&redis_url))
    } else {
        Arc::new(WordStore::new())
    };

    let app_state = web::Data::new(AppState::new(
        checker,
        word_store,
        admin_user,
        admin_password,
    ));

    let bind_addr = std::env::var("BIND_ADDR").unwrap_or_else(|_| "0.0.0.0:8080".to_string());

    info!("Korectif demarre sur http://{}", bind_addr);
    info!("Correcteur d'orthographe francais pret");

    // Rate limiter : 30 requêtes par minute par IP
    let governor_conf = GovernorConfigBuilder::default()
        .seconds_per_request(2)
        .burst_size(30)
        .finish()
        .unwrap();

    HttpServer::new(move || {
        App::new()
            .app_data(app_state.clone())
            // Logger HTTP (désactivable via DISABLE_REQUEST_LOG)
            .wrap(middleware::Logger::new("%a \"%r\" %s %b %Dms")
                .exclude_regex(if disable_request_log { ".*" } else { "^$" }))
            // Rate limiting sur /api/check
            .service(
                web::resource("/api/check")
                    .wrap(Governor::new(&governor_conf))
                    .route(web::post().to(api::check_text_handler))
            )
            // WebSocket temps réel
            .service(ws::ws_check)
            // API endpoints publics
            .service(api::list_languages)
            .service(api::health_check)
            // Proposition de mot (public)
            .service(api::propose_word)
            // Endpoints admin (protégés par Basic Auth)
            .service(api::list_words)
            .service(api::word_stats)
            .service(api::word_action)
            // Servir les fichiers statiques (frontend)
            .service(
                fs::Files::new("/", "./static")
                    .index_file("index.html")
            )
    })
    .bind(&bind_addr)?
    .run()
    .await
}