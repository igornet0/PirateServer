# TGMarket — local development
# Usage: make help

.DEFAULT_GOAL := help

ROOT        := $(abspath $(dir $(lastword $(MAKEFILE_LIST))))
BACKEND     := $(ROOT)/backend
FRONTEND    := $(ROOT)/frontend
ENV_EXAMPLE := $(ROOT)/.env.example
ENV_FILE    := $(BACKEND)/.env

COMPOSE     := docker compose
CARGO       := cargo
NPM         := npm

DB_HOST     := localhost
DB_PORT     := 5433
DB_USER     := tgmarket
HEALTH_URL  := http://localhost:8080/health

.PHONY: help setup env install db db-up db-down db-wait db-reset \
	backend frontend dev up down logs stop restart \
	build build-backend build-frontend \
	test check clean ps

help: ## Show available targets
	@echo "TGMarket local Makefile"
	@echo ""
	@grep -E '^[a-zA-Z_-]+:.*?## ' $(MAKEFILE_LIST) | \
		awk 'BEGIN {FS = ":.*?## "}; {printf "  \033[36m%-18s\033[0m %s\n", $$1, $$2}'
	@echo ""
	@echo "Quick start:  make setup && make dev"
	@echo "Docker all:   make up"
	@echo "Frontend:     http://localhost:5173"
	@echo "API:          http://localhost:8080"

# ---------------------------------------------------------------------------
# Setup
# ---------------------------------------------------------------------------

setup: env install ## Copy .env, install frontend deps, fetch Rust crates
	@echo "Setup complete. Run: make dev"

env: ## Ensure backend/.env exists (from .env.example)
	@if [ ! -f "$(ENV_FILE)" ]; then \
		cp "$(ENV_EXAMPLE)" "$(ENV_FILE)"; \
		echo "Created $(ENV_FILE)"; \
	else \
		echo "Exists: $(ENV_FILE)"; \
	fi

install: env ## npm install + cargo fetch
	@cd "$(FRONTEND)" && $(NPM) install
	@cd "$(BACKEND)" && $(CARGO) fetch
	@echo "Dependencies ready"

# ---------------------------------------------------------------------------
# Database (Postgres via Docker Compose)
# ---------------------------------------------------------------------------

db: db-up ## Alias for db-up

db-up: ## Start PostgreSQL (port 5433)
	@$(COMPOSE) up -d db
	@$(MAKE) --no-print-directory db-wait
	@echo "Postgres ready on $(DB_HOST):$(DB_PORT)"

db-down: ## Stop PostgreSQL
	@$(COMPOSE) stop db

db-wait: ## Wait until Postgres accepts connections
	@echo "Waiting for Postgres..."
	@i=0; \
	until $(COMPOSE) exec -T db pg_isready -U $(DB_USER) >/dev/null 2>&1; do \
		i=$$((i+1)); \
		if [ $$i -gt 60 ]; then echo "Postgres did not become ready"; exit 1; fi; \
		sleep 1; \
	done
	@echo "Postgres is healthy"

db-reset: ## Wipe DB volume and recreate (destructive)
	@$(COMPOSE) down -v
	@$(COMPOSE) up -d db
	@$(MAKE) --no-print-directory db-wait
	@echo "Database volume reset — migrations run on next backend start"

# ---------------------------------------------------------------------------
# Local processes (hot reload / cargo run)
# ---------------------------------------------------------------------------

backend: env db-wait ## Run API on :8080 (migrations apply on start)
	@cd "$(BACKEND)" && $(CARGO) run

frontend: ## Run Vite dev server on :5173
	@cd "$(FRONTEND)" && $(NPM) run dev

dev: env db-up ## Start DB + backend + frontend together
	@echo "Starting backend and frontend (Ctrl+C stops both)..."
	@trap 'kill 0' INT TERM EXIT; \
		(cd "$(BACKEND)" && $(CARGO) run) & \
		(cd "$(FRONTEND)" && $(NPM) run dev) & \
		wait

# ---------------------------------------------------------------------------
# Full Docker stack
# ---------------------------------------------------------------------------

up: ## Build and run full stack (db + backend + frontend)
	@$(COMPOSE) up --build -d
	@echo "Stack up:"
	@echo "  Frontend  http://localhost:5173"
	@echo "  API       http://localhost:8080"
	@echo "  OpenAPI   http://localhost:8080/api-docs/openapi.json"

down: ## Stop all Compose services
	@$(COMPOSE) down

restart: ## Restart Compose stack
	@$(COMPOSE) restart

logs: ## Tail Compose logs
	@$(COMPOSE) logs -f --tail=200

ps: ## Show Compose service status
	@$(COMPOSE) ps

stop: down ## Alias for down

# ---------------------------------------------------------------------------
# Build / test
# ---------------------------------------------------------------------------

build: build-backend build-frontend ## Build backend binary + frontend dist

build-backend: ## cargo build --release
	@cd "$(BACKEND)" && $(CARGO) build --release

build-frontend: ## npm run build
	@cd "$(FRONTEND)" && $(NPM) run build

check: ## Typecheck / compile without running
	@cd "$(BACKEND)" && $(CARGO) check
	@cd "$(FRONTEND)" && npx tsc -b --pretty false

test: ## Run backend unit tests
	@cd "$(BACKEND)" && $(CARGO) test

# ---------------------------------------------------------------------------
# Cleanup
# ---------------------------------------------------------------------------

clean: ## Remove build artifacts (keeps node_modules / target unless clean-all)
	@cd "$(BACKEND)" && $(CARGO) clean
	@rm -rf "$(FRONTEND)/dist"
	@echo "Cleaned cargo target and frontend/dist"

clean-all: clean down ## Clean + stop compose + remove frontend node_modules
	@rm -rf "$(FRONTEND)/node_modules"
	@echo "Removed node_modules"
