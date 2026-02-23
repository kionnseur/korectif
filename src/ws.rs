use actix_web::{web, HttpRequest, HttpResponse, get};
use actix_ws::Message;
use futures_util::StreamExt;
use crate::api::AppState;
use crate::checker::CheckRequest;

/// WebSocket endpoint pour la vérification en temps réel
/// Le client envoie du JSON identique à /api/check, reçoit les corrections en retour
#[get("/ws/check")]
pub async fn ws_check(
    req: HttpRequest,
    stream: web::Payload,
    data: web::Data<AppState>,
) -> Result<HttpResponse, actix_web::Error> {
    let (response, mut session, mut msg_stream) = actix_ws::handle(&req, stream)?;

    // Spawner une tâche pour gérer les messages
    actix_web::rt::spawn(async move {
        while let Some(Ok(msg)) = msg_stream.next().await {
            match msg {
                Message::Text(text) => {
                    // Parser la requête JSON
                    let check_req: CheckRequest = match serde_json::from_str(&text) {
                        Ok(r) => r,
                        Err(_) => {
                            let err = serde_json::json!({ "error": "JSON invalide" });
                            let _ = session.text(err.to_string()).await;
                            continue;
                        }
                    };

                    // Limite de taille
                    if check_req.text.len() > 10_000 {
                        let err = serde_json::json!({
                            "error": "Le texte dépasse la limite de 10000 caractères."
                        });
                        let _ = session.text(err.to_string()).await;
                        continue;
                    }

                    // Normaliser
                    let normalized = check_req.text.replace('\u{2019}', "'");
                    let cache_key = format!("{}:{}", check_req.language, &normalized);

                    // Vérifier le cache
                    if let Ok(mut cache) = data.cache.lock() {
                        if let Some(cached) = cache.get(&cache_key) {
                            if let Ok(json) = serde_json::to_string(cached) {
                                let _ = session.text(json).await;
                                continue;
                            }
                        }
                    }

                    // Exécuter la vérification
                    let user_words = data.word_store.approved_words();
                    let response = data.checker.check_with_user_words(
                        &normalized,
                        &check_req.language,
                        &user_words,
                    );

                    // Mettre en cache
                    if let Ok(mut cache) = data.cache.lock() {
                        cache.put(cache_key, response.clone());
                    }

                    // Envoyer la réponse
                    if let Ok(json) = serde_json::to_string(&response) {
                        let _ = session.text(json).await;
                    }
                }
                Message::Ping(bytes) => {
                    let _ = session.pong(&bytes).await;
                }
                Message::Close(_) => break,
                _ => {}
            }
        }
    });

    Ok(response)
}
