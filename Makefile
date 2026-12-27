# Desktop uses the GPUI workspace. Node is only needed for the site and JS tests.
# Compatible with macOS's GNU Make 3.81. Recipes require a POSIX shell.
SHELL := /bin/sh
.DEFAULT_GOAL := help
# Keep aggregate checks ordered, including when invoked with make -j.
.NOTPARALLEL:

PNPM ?= pnpm
CARGO ?= cargo
PYTHON ?= $(if $(filter Windows_NT,$(OS)),python,python3)
ARGS ?=
QTERM_LISTEN ?= 127.0.0.1:8080
QTERM_PUBLIC_ORIGIN ?= http://127.0.0.1:8080
QTERM_PASSWORD_FILE ?= $(if $(QTERM_PASSWORD_HASH_FILE),,$(CURDIR)/.server-secrets/password)
QTERM_DATA_DIR ?= $(CURDIR)/.server-data

.PHONY: help install install-local dev dev-web dev-demo build build-web package preview \
        check check-web check-rust check-size lint typecheck \
        test test-web test-unit test-rust test-watch fmt fmt-check lint-rust \
        build-site preview-site test-demo check-site audit-rust \
        dev-server server-password dev-gpui check-gpui package-gpui check-server package-server

help: ## Show available commands
	@awk 'BEGIN { print "Qterm development commands:\n" } /^[a-zA-Z0-9_-]+:.*## / { split($$0, parts, "## "); sub(/:.*/, "", parts[1]); printf "  make %-16s %s\n", parts[1], parts[2] } END { print "\nPass extra arguments to supported targets with ARGS=\"...\"; see docs/DEVELOPMENT.md." }' Makefile

install: ## Install pinned frontend dependencies
	$(PNPM) install --frozen-lockfile

install-local: ## Compatibility entry for mise run install-local on macOS and Windows x64
	$(PYTHON) scripts/gpui_install_local.py $(ARGS)

dev-gpui: ## Run Qterm Dev with its own desktop profile
	cd desktop-gpui && $(CARGO) run --locked -p qterm-desktop -- $(ARGS)

check-gpui: ## Check the native desktop without installing JS dependencies
	cd desktop-gpui && $(CARGO) fmt --all -- --check
	cd desktop-gpui && $(CARGO) clippy --workspace --all-features --all-targets --locked -- -D warnings
	cd desktop-gpui && $(CARGO) test --workspace --all-features --all-targets --locked

package-gpui: ## Pack an independent preview without publishing
	$(PYTHON) scripts/package-gpui.py $(ARGS)

package-server: ## Pack an independent x64 API-only test bundle
	$(PYTHON) scripts/package-server.py $(ARGS)

check-server: ## Check Rust API, core, protocol, terminal and native client
	cd crates && $(CARGO) fmt --all -- --check
	cd crates && $(CARGO) test --workspace --all-targets --all-features --locked
	cd crates && $(CARGO) clippy --workspace --all-targets --all-features --locked -- -D warnings

dev: dev-gpui ## Run Qterm Dev with isolated local settings

dev-web: ## Run the website with its simulated workspace
	$(PNPM) dev $(ARGS)

dev-server: ## Run the Qterm API server
	QTERM_LISTEN="$(QTERM_LISTEN)" QTERM_PUBLIC_ORIGIN="$(QTERM_PUBLIC_ORIGIN)" \
	QTERM_PASSWORD_FILE="$(QTERM_PASSWORD_FILE)" QTERM_PASSWORD_HASH_FILE="$(QTERM_PASSWORD_HASH_FILE)" \
	QTERM_DATA_DIR="$(QTERM_DATA_DIR)" \
	$(CARGO) run --manifest-path crates/Cargo.toml --locked -p qterm-server $(ARGS)

server-password: ## Read a login password from stdin and print its Argon2id hash
	@$(CARGO) run --manifest-path crates/Cargo.toml --locked -p qterm-server -- hash-password

dev-demo: ## Run the website's simulated workspace demo
	$(PNPM) dev:demo $(ARGS)

build: ## Build the native desktop executable
	@cd desktop-gpui && $(CARGO) build --locked -p qterm-desktop $(ARGS)

build-web: build-site ## Build website and demo assets

package: package-gpui ## Package the native desktop for this platform

preview: preview-site ## Preview the built website

check: check-gpui check-server check-web ## Run desktop, shared Rust and site checks

check-web: ## Verify source sizes, lint, tests, types and site output
	$(PNPM) check

check-rust: check-gpui check-server ## Check both Rust workspaces

check-size: ## Check source-size limits
	$(PNPM) check:source-size

lint: ## Lint frontend code
	$(PNPM) lint

typecheck: ## Type-check frontend code
	$(PNPM) typecheck

test: test-web test-rust ## Run frontend, script and Rust tests

test-web: ## Run frontend and repository script tests
	$(PNPM) test

test-unit: ## Run Vitest once; supports file paths and filters via ARGS
	$(PNPM) exec vitest run --config vite.site.config.ts $(ARGS)

test-rust: ## Run Rust tests with all targets and features
	$(CARGO) test --manifest-path crates/Cargo.toml --workspace --all-targets --all-features --locked $(ARGS)
	cd desktop-gpui && $(CARGO) test --workspace --all-targets --all-features --locked $(ARGS)

test-watch: ## Run frontend tests in watch mode
	$(PNPM) test:watch $(ARGS)

fmt: ## Apply Rust formatting
	$(CARGO) fmt --manifest-path crates/Cargo.toml --all
	cd desktop-gpui && $(CARGO) fmt --all

fmt-check: ## Check Rust formatting without changing files
	$(CARGO) fmt --manifest-path crates/Cargo.toml --all -- --check
	cd desktop-gpui && $(CARGO) fmt --all --check

lint-rust: ## Run Clippy for all targets and features; reject warnings
	$(CARGO) clippy --manifest-path crates/Cargo.toml --workspace --all-targets --all-features --locked -- -D warnings
	cd desktop-gpui && $(CARGO) clippy --workspace --all-targets --all-features --locked -- -D warnings

build-site: ## Build the website and browser demo
	$(PNPM) build:site

preview-site: ## Preview the built website
	$(PNPM) preview:site $(ARGS)

test-demo: ## Run browser-demo tests
	$(PNPM) test:demo $(ARGS)

check-site: ## Verify website build and browser-only demo assets
	$(PNPM) check:site

audit-rust: ## Audit Rust dependencies (requires cargo-audit)
	cd crates && $(CARGO) audit
	cd desktop-gpui && $(CARGO) audit
