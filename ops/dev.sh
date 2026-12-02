#!/usr/bin/env bash
# Sviluppo: API (Laravel Rust, nel container con Rust 1.99) e pagine insieme, con le porte di .env
# (SERVER_PORT/BIND per l'API, WEB_PORT per le pagine). Ctrl-C li ferma tutti e due; se uno dei due
# si ferma da solo (porta occupata…), si ferma anche l'altro.
set -euo pipefail
cd "$(dirname "$0")/.."
set -a && . ./.env && set +a
trap 'trap - EXIT; kill 0; docker ps -q --filter label=gestionale-laravel-dev | xargs -r docker stop >/dev/null' INT TERM EXIT
DOCKER_LABEL=gestionale-laravel-dev ops/cargo.sh run &
npm --prefix web run dev &
wait -n
