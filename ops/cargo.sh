#!/usr/bin/env bash
# Cargo con Rust 1.99 (Laravel Rust lo richiede; l'host ha una versione più vecchia), nel
# container `gestionale-rust-tools`, in rete con l'host (database, Mailpit). Es.: ops/cargo.sh run -- migrate
set -euo pipefail
cd "$(dirname "$0")/.."
exec docker run --rm -i --network host ${DOCKER_LABEL:+--label "$DOCKER_LABEL"} \
    -v cargo-registry:/usr/local/cargo/registry \
    -v gestionale-laravel-target:/target -e CARGO_TARGET_DIR=/target \
    ${ENV_FILE:+--env-file "$ENV_FILE"} \
    -v "$PWD":/w -w /w gestionale-rust-tools \
    sh -c 'cargo "$@"; s=$?; chown -f 1000:1000 Cargo.lock; chown -Rf 1000:1000 storage 2>/dev/null; exit $s' cargo "$@"
