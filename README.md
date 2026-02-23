# Korectif

Correcteur d'orthographe francais en temps reel, propulse par **Rust** pour la performance et la sobriete energetique.

## Fonctionnalites

- **Correction en temps reel** : les erreurs sont detectees pendant la frappe
- **Types d'erreurs detectes** :
  - Orthographe (mots inconnus, suggestions par distance de Levenshtein)
  - Grammaire (regles courantes du francais)
  - Conjugaison (confusion participe passe / infinitif)
  - Erreurs courantes ("comme meme" -> "quand meme", etc.)
  - Typographie (espaces, ponctuation francaise)
- **Explications** pour chaque correction
- **Suggestions cliquables** pour appliquer directement la correction
- **Architecture extensible** : ajout facile de nouvelles langues via le trait `Language`

## Lancement local

```bash
# Mode developpement
cargo run

# Mode production (optimise)
cargo run --release
```

L'application sera accessible sur **http://localhost:8080**

## Deploiement Docker

```bash
# Build et lancement
docker compose up -d

# Ou manuellement
docker build -t korectif .
docker run -p 8080:8080 korectif
```

## Architecture

```
src/
  main.rs              # Point d'entree, serveur Actix-Web
  api.rs               # Endpoints REST (/api/check, /api/languages, /api/health)
  checker/
    mod.rs             # Module principal du correcteur
    engine.rs          # SpellChecker, types Correction/CheckRequest/CheckResponse
    language.rs        # Trait Language (interface pour chaque langue)
    french/
      mod.rs           # Implementation francaise (Levenshtein, verification)
      dictionary.rs    # Dictionnaire de mots francais
      rules.rs         # Regles de grammaire francaises
      common_mistakes.rs # Table des erreurs courantes
static/
  index.html           # Interface utilisateur
  js/app.js            # Logique frontend (debounce, appels API, rendu)
  styles/main.css      # Styles (theme sombre)
```

## Ajouter une nouvelle langue

1. Creer un dossier `src/checker/english/` (par exemple)
2. Implementer le trait `Language`
3. L'enregistrer dans `main.rs` : `checker.add_language(Box::new(English::new()));`

## API

- **POST** `/api/check` : Envoyer un texte pour verification
- **GET** `/api/languages` : Lister les langues disponibles
- **GET** `/api/health` : Verification de sante du service

## Performance

- Temps de reponse : < 1ms pour des textes courts, ~30-80ms pour des textes longs
- Memoire : ~10-30 Mo en fonctionnement
- Binaire release : ~5 Mo (avec LTO et strip)
- Image Docker : ~30 Mo (Debian slim)
