# Grignote web : image de l'appli. Contexte de construction = la RACINE du dépôt :
#   docker build -f web/Dockerfile -t grignote-web .
# Image rust épinglée par digest ; Cargo.lock versionné ; les tests passent AVANT le binaire :
# un test rouge ne produit pas d'image.
FROM rust:1.99.0-slim-bookworm@sha256:2c3a22f0a5533ea2dd5a16627bc841228151faa2d4de2644ac9987e4a2f1f2fa AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY web/Cargo.toml web/Cargo.toml
COPY menu/Cargo.toml menu/Cargo.toml
COPY collector/Cargo.toml collector/Cargo.toml
# Cache des dépendances : menu (app Mac) et collector ne sont pas construits ici, un stub suffit au workspace.
RUN mkdir -p web/src menu/src collector/src && echo 'fn main() {}' > web/src/main.rs && echo 'fn main() {}' > menu/src/main.rs && echo 'fn main() {}' > collector/src/main.rs \
 && cargo fetch --locked && rm -r web/src menu/src collector/src
COPY web/src web/src
COPY web/static web/static
RUN mkdir -p menu/src collector/src && echo 'fn main() {}' > menu/src/main.rs && echo 'fn main() {}' > collector/src/main.rs \
 && cargo test -p grignote --release --locked --offline --quiet \
 && cargo build -p grignote --release --locked --offline \
 && cp target/release/grignote /grignote

# Exécution : debian trixie-slim épinglée (glibc 2.41 ≥ 2.36 de bookworm, libgcc_s pour l'unwind).
FROM debian:trixie-slim@sha256:8aa5a7bf5a1955bddbe7d74fcdd0b91ab30e74362a8b73af672b0481b35b44a0
LABEL org.opencontainers.image.title="grignote" \
      org.opencontainers.image.source="https://github.com/Fguarien/grignote" \
      org.opencontainers.image.licenses="MIT"
COPY --from=build /grignote /usr/local/bin/grignote
USER 1000:1000
EXPOSE 8080
HEALTHCHECK --interval=60s --timeout=5s --retries=3 CMD ["/usr/local/bin/grignote", "--sante"]
ENTRYPOINT ["/usr/local/bin/grignote"]
