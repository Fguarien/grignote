# grignote — image de l'appli (Rust, doctrine docs).
# Construction : MÊME image rust que docs, épinglée par digest (1.99.0, > 7 j).
# Cargo.lock versionné, toutes les crates déjà admises par quarantaine-crates (fleet-tools) ;
# les tests passent AVANT le binaire : un test rouge ne produit pas d'image.
FROM rust:1.99.0-slim-bookworm@sha256:2c3a22f0a5533ea2dd5a16627bc841228151faa2d4de2644ac9987e4a2f1f2fa AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
RUN mkdir src && echo 'fn main() {}' > src/main.rs && cargo fetch --locked && rm -r src
COPY src src
COPY static static
RUN cargo test --release --locked --offline --quiet \
 && cargo build --release --locked --offline \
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
