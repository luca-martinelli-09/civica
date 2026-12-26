# syntax=docker/dockerfile:1
# Le due immagini di produzione, dallo stesso Dockerfile:
#   --target api  il binario Rust (API, worker delle code, scheduler, migrazioni e comandi)
#   --target web  le pagine SvelteKit (adapter-node)
# Le costruisce .github/workflows/images.yml; esempio di avvio in ops/production/.

ARG RUST_VERSION=1.100
ARG NODE_VERSION=26

# ---------------------------------------------------------------- API (Rust)
# cargo-chef: le dipendenze si compilano in uno strato a parte, che resta nella cache finché
# Cargo.toml e Cargo.lock non cambiano.
# col digest (cambia con RUST_VERSION): un'etichetta riscritta non entra nel binario di produzione
FROM lukemathwalker/cargo-chef:latest-rust-${RUST_VERSION}-slim-trixie@sha256:155d5eaab858c31da5cb7eb8fcd7f14c9efd084c60f47b46708eb0a13a5b75fe AS chef
WORKDIR /src

FROM chef AS planner
COPY . .
RUN cargo chef prepare --recipe-path recipe.json

FROM chef AS api-build
COPY --from=planner /src/recipe.json recipe.json
RUN cargo chef cook --release --locked --bin gestionale --recipe-path recipe.json
COPY . .
RUN cargo build --release --locked --bin gestionale \
 && cp target/release/gestionale /usr/local/bin/gestionale

FROM debian:trixie-slim AS api
# certificati per Stripe, SSO e SMTP in TLS; curl per il controllo di salute; tzdata per l'ora locale
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates curl tzdata \
 && rm -rf /var/lib/apt/lists/* \
 && useradd --system --uid 10001 --home-dir /app --shell /usr/sbin/nologin civica \
 && mkdir -p /app/storage/app /app/storage/backup \
 && chown -R civica:civica /app
COPY --from=api-build /usr/local/bin/gestionale /usr/local/bin/gestionale
WORKDIR /app
USER civica
# Migrazioni, modelli dei documenti, testi e profili sono dentro il binario: in /app serve solo
# storage/ (file degli enti e backup), da montare come volume.
ENV APP_BASE_PATH=/app \
    APP_ENV=production \
    APP_DEBUG=false \
    SERVER_HOST=0.0.0.0 \
    SERVER_PORT=3110 \
    DB_CONNECTION=postgres \
    DB_MAX_CONNECTIONS=20 \
    QUEUE_CONNECTION=database \
    CACHE_STORE=database \
    SESSION_DRIVER=database \
    SESSION_COOKIE=sid \
    SESSION_LIFETIME=43200 \
    APP_NAME=Civica \
    MAIL_MAILER=smtp \
    MAIL_FROM_NAME=Civica \
    BACKUP_DIR=/app/storage/backup \
    TZ=Europe/Rome
EXPOSE 3110
VOLUME ["/app/storage"]
HEALTHCHECK --interval=15s --timeout=3s --start-period=20s --retries=5 \
    CMD curl -fsS http://127.0.0.1:${SERVER_PORT}/health >/dev/null || exit 1
ENTRYPOINT ["gestionale"]
# senza argomenti serve l'API; `queue:work`, `schedule:work`, `migrate --force --database owner`…
CMD []

# ---------------------------------------------------------------- Pagine (SvelteKit)
FROM node:${NODE_VERSION}-slim AS web-build
WORKDIR /src/web
COPY web/package.json web/package-lock.json ./
RUN npm ci
COPY web/ ./
# i testi legali pubblici (web/src/lib/legal.ts) vengono da docs/legal
COPY docs/legal /src/docs/legal
RUN npm run build && npm prune --omit=dev

FROM node:${NODE_VERSION}-slim AS web
WORKDIR /app
ENV NODE_ENV=production \
    HOST=0.0.0.0 \
    PORT=3000 \
    API_ORIGIN=http://api:3110 \
    PROTOCOL_HEADER=x-forwarded-proto \
    HOST_HEADER=x-forwarded-host \
    ADDRESS_HEADER=x-forwarded-for \
    XFF_DEPTH=1 \
    TZ=Europe/Rome
COPY --from=web-build --chown=node:node /src/web/build ./build
COPY --from=web-build --chown=node:node /src/web/node_modules ./node_modules
COPY --from=web-build --chown=node:node /src/web/package.json ./package.json
USER node
EXPOSE 3000
HEALTHCHECK --interval=15s --timeout=3s --start-period=10s --retries=5 \
    CMD node -e "fetch('http://127.0.0.1:'+process.env.PORT+'/robots.txt').then(r=>process.exit(r.ok?0:1),()=>process.exit(1))"
CMD ["node", "build"]
