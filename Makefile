.PHONY: dev\:up dev\:down db\:migrate db\:reset logs\:tail

DEV_COMPOSE ?= docker compose -f infra/docker/docker-compose.yml
MIGRATOR ?= cargo run --package app-db-cli --bin app-db-cli

## Bring up Postgres and sandbox worker
dev\:up:
	$(DEV_COMPOSE) up -d --build

## Stop and remove containers
dev\:down:
	$(DEV_COMPOSE) down -v

## Apply database migrations using the Rust migrator
db\:migrate:
	$(MIGRATOR) migrate

## Drop and recreate the database, then re-run migrations and seeds
db\:reset:
	$(MIGRATOR) reset --seed

## Tail logs from all docker-compose services
logs\:tail:
	$(DEV_COMPOSE) logs -f --tail=200
