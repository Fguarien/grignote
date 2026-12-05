# grignote-collector : image du collecteur. Contexte de construction = la RACINE du dépôt :
#   docker build -f collector/Dockerfile -t grignote-collector .
# Même base épinglée que web/Dockerfile ; les tests passent AVANT le binaire.
FROM rust:1.99.0-slim-bookworm@sha256:2c3a22f0a5533ea2dd5a16627bc841228151faa2d4de2644ac9987e4a2f1f2fa AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY web/Cargo.toml web/Cargo.toml
COPY menu/Cargo.toml menu/Cargo.toml
COPY collector/Cargo.toml collector/Cargo.toml
# Cache des dépendances : web et menu ne sont pas construits ici, un stub suffit au workspace.
RUN mkdir -p web/src menu/src collector/src \
 && for m in web menu collector; do echo 'fn main() {}' > $m/src/main.rs; done \
 && cargo fetch --locked && rm -r web/src menu/src collector/src
COPY collector collector
COPY web/examples web/examples
RUN mkdir -p web/src menu/src && echo 'fn main() {}' > web/src/main.rs && echo 'fn main() {}' > menu/src/main.rs \
 && cargo test -p grignote-collector --release --locked --offline --quiet \
 && cargo build -p grignote-collector --release --locked --offline \
 && cp target/release/grignote-collector /grignote-collector

# Exécution : le collecteur appelle `curl` (clé d'API sur stdin, jamais en argv).
FROM debian:trixie-slim@sha256:8aa5a7bf5a1955bddbe7d74fcdd0b91ab30e74362a8b73af672b0481b35b44a0
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl \
 && rm -rf /var/lib/apt/lists/*
LABEL org.opencontainers.image.title="grignote-collector" \
      org.opencontainers.image.source="https://github.com/Fguarien/grignote" \
      org.opencontainers.image.licenses="MIT"
COPY --from=build /grignote-collector /usr/local/bin/grignote-collector
USER 1000:1000
ENTRYPOINT ["/usr/local/bin/grignote-collector"]
