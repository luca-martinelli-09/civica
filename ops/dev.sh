#!/usr/bin/env bash
# Sviluppo: API, worker delle code e scheduler (Laravel Rust, nel container con Rust 1.99) e pagine
# insieme, con le porte di .env (SERVER_PORT/BIND per l'API, WEB_PORT per le pagine). Ctrl-C li
# ferma tutti; se uno si ferma da solo (porta occupata…), si fermano anche gli altri.
set -euo pipefail
cd "$(dirname "$0")/.."
set -a && . ./.env && set +a
trap 'trap - EXIT; kill 0; docker ps -q --filter label=gestionale-laravel-dev | xargs -r docker stop >/dev/null' INT TERM EXIT
DOCKER_LABEL=gestionale-laravel-dev ops/cargo.sh run &
# il worker e lo scheduler aspettano che la prima compilazione finisca (lucchetto di cargo)
DOCKER_LABEL=gestionale-laravel-dev ops/cargo.sh run -- queue:work &
# lo scheduler rilancia il proprio eseguibile a ogni giro: se una compilazione lo sostituisce
# (test, clippy) esce con «No such file or directory»; si riavvia da solo invece di fermare tutto
(while :; do DOCKER_LABEL=gestionale-laravel-dev ops/cargo.sh run -- schedule:work || true; sleep 5; done) &
npm --prefix web run dev &
wait -n
