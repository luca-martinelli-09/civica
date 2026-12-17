#!/usr/bin/env bash
# Cargo con Rust 1.100 (Laravel Rust lo richiede; l'host ha una versione più vecchia), nel
# container `gestionale-rust-tools`, in rete con l'host (database, Mailpit). Es.: ops/cargo.sh run -- migrate
# Un worktree usa la sua cartella di compilazione (CARGO_TARGET_VOLUME=…): se no ricompila il
# programma che gira dalla cartella principale e lo scheduler non lo trova più.
# Finito il lavoro quella cartella si toglie (docker volume rm …): pesa decine di GB.
# Le variabili dei comandi (OPERATOR_PASSWORD…) passano per nome, se sono impostate: il valore non
# compare nella riga di comando di docker.
set -euo pipefail
cd "$(dirname "$0")/.."
exec docker run --rm -i --network host ${DOCKER_LABEL:+--label "$DOCKER_LABEL"} \
    -v cargo-registry:/usr/local/cargo/registry \
    -v "${CARGO_TARGET_VOLUME:-gestionale-laravel-target}":/target -e CARGO_TARGET_DIR=/target \
    ${ENV_FILE:+--env-file "$ENV_FILE"} \
    ${OPERATOR_PASSWORD+-e OPERATOR_PASSWORD} \
    -v "$PWD":/w -w /w gestionale-rust-tools \
    sh -c 'cargo "$@"; s=$?; chown -f 1000:1000 Cargo.lock; chown -Rf 1000:1000 storage 2>/dev/null; exit $s' cargo "$@"
