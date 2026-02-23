# ─── Étape 1 : Build ───
FROM rust:slim AS builder

WORKDIR /app

# Copier les fichiers de dépendances d'abord (pour le cache Docker)
COPY Cargo.toml Cargo.lock* ./

# Créer un faux main.rs pour compiler les dépendances
RUN mkdir src && echo "fn main() {}" > src/main.rs
RUN cargo build --release --features redis-store 2>/dev/null || true
RUN rm -rf src

# Copier le code source réel
COPY src/ src/

# Rebuild avec le vrai code
RUN cargo build --release --features redis-store

# ─── Étape 2 : Image minimale ───
FROM debian:bookworm-slim

RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates wget \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /app

# Copier le binaire compilé
COPY --from=builder /app/target/release/korectif /app/korectif

# Copier les fichiers statiques
COPY static/ /app/static/

# Copier les données (dictionnaires et erreurs courantes)
COPY data/ /app/data/

# Port exposé
EXPOSE 8080

# Variables d'environnement
ENV BIND_ADDR=0.0.0.0:8080
ENV LOG_LEVEL=info
ENV RUST_LOG=info

# Lancer l'application
CMD ["./korectif"]
