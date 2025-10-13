set shell := ["powershell.exe", "-NoLogo", "-NoProfile", "-ExecutionPolicy", "Bypass", "-Command"]

export DEV_COMPOSE := "docker compose -f infra/docker/docker-compose.yml"
export MIGRATOR := "cargo run --package app-db-cli --bin app-db-cli"

alias default := help

## Bring up Postgres and sandbox worker
command dev:up:
    {{ DEV_COMPOSE }} up -d --build

## Stop and remove containers
command dev:down:
    {{ DEV_COMPOSE }} down -v

## Apply database migrations
command db:migrate:
    {{ MIGRATOR }} migrate

## Drop database, re-run migrations and seed data
command db:reset:
    {{ MIGRATOR }} reset --seed

## Tail docker-compose logs
command logs:tail:
    {{ DEV_COMPOSE }} logs -f --tail=200

## Print available recipes
command help:
    just --list
