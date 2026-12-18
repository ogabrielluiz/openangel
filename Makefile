export PATH := $(HOME)/.cargo/bin:$(PATH)
CARGO ?= cargo

.PHONY: test fmt lint examples setup check-tools

test:
	"$(CARGO)" test --workspace

check-tools:
	@python3 -c 'import sys; sys.exit(0 if sys.version_info >= (3, 11) else "OpenAngel checks need Python 3.11 or newer. Try: uv run --no-project --python 3.12 make setup check demo-check interop-check")'
	@node -e 'if (parseInt(process.versions.node, 10) < 25) { console.error("OpenAngel checks need Node.js 25 or newer."); process.exit(1) }'

setup: check-tools
	pnpm --dir implementations/bento install --frozen-lockfile
	pnpm --dir sdks/typescript install --frozen-lockfile

fmt:
	"$(CARGO)" fmt --all

lint:
	"$(CARGO)" fmt --all -- --check
	"$(CARGO)" clippy --workspace --all-targets -- -D warnings

examples:
	UPDATE_EXAMPLES=1 "$(CARGO)" test --test recorder lunch_examples_match_real_exchanges

.PHONY: interop-check recipient-check recipient-check-reference recipient-check-bento recipient-check-selftest deletion-check

interop-check: check-tools
	$(MAKE) personal-check
	$(MAKE) recipient-check-reference
	$(MAKE) recipient-check-bento
	$(MAKE) recipient-check-selftest

recipient-check:
	"$(CARGO)" build --workspace --bins
	./target/debug/openangel-recipient-check --work-dir target $(CHECK_ARGS) -- $(CMD)

recipient-check-reference:
	$(MAKE) recipient-check CMD=./target/debug/openangel-reference-recipient

DELIVERY_AGENT ?= implementations/bento

recipient-check-bento:
	$(MAKE) recipient-check CMD='node "$(DELIVERY_AGENT)/src/main.ts"'

deletion-check:
	$(MAKE) recipient-check-reference CHECK_ARGS=--check-restores
	$(MAKE) recipient-check-bento CHECK_ARGS=--check-restores

recipient-check-selftest:
	"$(CARGO)" build --workspace --bins
	OA_TEST_AGENT="$(CURDIR)/target/debug/openangel-agent" \
	OA_TEST_REFERENCE="$(CURDIR)/target/debug/openangel-reference-recipient" \
	"$(CARGO)" test -p openangel-conformance --bin openangel-recipient-check --test recipient --test restores -- --include-ignored --show-output --test-threads=1

.PHONY: personal-check test-personal-check registration-check

registration-check:
	"$(CARGO)" build --bin openangel-agent
	python3 -B conformance/test_registration.py -v

personal-check: export PERSONAL_AGENT := $(value PERSONAL_AGENT)
personal-check:
ifeq ($(origin PERSONAL_AGENT),undefined)
	"$(CARGO)" build --bin openangel-agent
	python3 -I -B conformance/personal_check.py --open-limit 5
else
	python3 -I -B conformance/personal_check.py --agent "$$PERSONAL_AGENT"
endif

test-personal-check:
	python3 -B -m unittest discover -s conformance -p test_personal_check.py -v

.PHONY: sdk-build sdk-check sdk-demo sdk-browser-check suggestion-check https-lab-test

sdk-build:
	@test -d sdks/typescript/node_modules || { echo 'Run make setup from the repository root first.' >&2; exit 1; }
	mkdir -p target/sdks
	pnpm --dir sdks/typescript pack --pack-destination "$(CURDIR)/target/sdks"
	uv build --wheel sdks/python --out-dir target/sdks
	cd target/sdks && shasum -a 256 openangel-sdk-0.1.0-alpha.1.tgz openangel_sdk-0.1.0a1-py3-none-any.whl > SHA256SUMS

suggestion-check: sdk-build
	"$(CARGO)" build --bin openangel-agent
	PYTHONPATH=conformance python3 -B demo/suggestions/check.py

sdk-check: suggestion-check
	pnpm --dir sdks/typescript test
	pnpm --dir sdks/typescript exec tsc -p ../../demo/https/tsconfig.json
	PYTHONPATH=sdks/python/src python3 -B -m unittest discover -s sdks/python/tests -v
	PYTHONPATH=sdks/python/src python3 -B -m unittest discover -s sdks/examples -v
	python3 -B conformance/sdk_check.py

https-lab-test:
	python3 -B -m unittest discover -s demo/https -p 'test_*.py' -v

.PHONY: decidim-test decidim-check

decidim-test:
	"$(CARGO)" build --bin openangel-agent
	PYTHONPATH=conformance:sdks/python/src python3 -B -m unittest discover -s demo/decidim -v

decidim-check:
	"$(CARGO)" build --bin openangel-agent
	PYTHONPATH=conformance:sdks/python/src python3 -B demo/decidim/check.py

sdk-browser-check: sdk-build
	"$(CARGO)" build --bin openangel-agent
	PYTHONDONTWRITEBYTECODE=1 uv run --no-project --script conformance/sdk_browser.py $(BROWSER_ARGS)

SDK ?= typescript

sdk-demo: sdk-build
	"$(CARGO)" build --bin openangel-agent
	python3 -B conformance/sdk_check.py --demo "$(SDK)"

.PHONY: retry-check
LEGACY_AGENT ?= target/debug/openangel-agent

retry-check: export PYTHONPATH := conformance:sdks/python/src
retry-check:
	python3 -B -m unittest discover -s experiments/request-retry -v
	"$(CARGO)" build --locked --bin openangel-agent --bin openangel-reference-recipient
	python3 -B experiments/request-retry/check.py "$(LEGACY_AGENT)" --legacy
	python3 -B experiments/request-retry/company_limit.py "$(LEGACY_AGENT)" -- target/debug/openangel-reference-recipient
	"$(CARGO)" build --locked --bin openangel-agent --features request-retry --target-dir target/retry
	"$(CARGO)" test --locked -p openangel-agent --lib --features request-retry --target-dir target/retry
	python3 -B experiments/request-retry/check.py target/retry/debug/openangel-agent --plain target/debug/openangel-agent
	python3 -B experiments/request-retry/company_restart.py "$(LEGACY_AGENT)" target/retry/debug/openangel-agent

.PHONY: serve

DATA_DIR ?= data

serve:
	"$(CARGO)" run --bin openangel-agent -- serve --data-dir "$(DATA_DIR)"

.PHONY: baseline

baseline:
	"$(CARGO)" build --release --bin openangel-agent
	python3 -I -B implementations/personal-agent/scripts/baseline.py

.PHONY: screens

screens:
	"$(CARGO)" build --bin openangel-agent
	python3 -I -B demo/screens.py

.PHONY: draft-live

define require_draft_settings
$(if $(strip $(DRAFT_ENDPOINT)),,$(error Set DRAFT_ENDPOINT to the URL of your OpenAI-compatible drafting server))
$(if $(strip $(DRAFT_MODEL)),,$(error Set DRAFT_MODEL to the name of the model served at DRAFT_ENDPOINT))
$(if $(filter undefined,$(origin DRAFT_KEY_FILE)),$(error Set DRAFT_KEY_FILE to a bearer-key file or pass DRAFT_KEY_FILE= for a server that needs no key))
endef

draft-live:
	$(require_draft_settings)
	"$(CARGO)" build --bin openangel-agent
	python3 -B demo/draft_live.py "$(DRAFT_ENDPOINT)" "$(DRAFT_MODEL)" "$(DRAFT_KEY_FILE)"

.PHONY: claude-server test-claude-server

claude-server:
	$(if $(strip $(CLAUDE_KEY_FILE)),,$(error Set CLAUDE_KEY_FILE to the file for the Claude adapter's private bearer key))
	python3 -B demo/claude_server.py --key-file "$(CLAUDE_KEY_FILE)"

test-claude-server:
	python3 -B -m unittest discover -s demo -p test_claude_server.py -v

.PHONY: vocabulary-check

vocabulary-check: export PYTHONPATH := conformance:sdks/python/src
vocabulary-check: check-tools
	"$(CARGO)" build --locked --bin openangel-agent
	pnpm --dir sdks/typescript run build
	python3 -B -m unittest discover -s experiments/vocabulary -v
	node --test experiments/vocabulary/forum.test.mjs
	python3 -B experiments/vocabulary/compare.py
	python3 -B experiments/vocabulary/sdk_check.py

.PHONY: demo-check

demo-check:
	"$(CARGO)" build --bin openangel-agent
	python3 -B demo/demo.py check

.PHONY: demo-live

demo-live:
	$(require_draft_settings)
	"$(CARGO)" build --bin openangel-agent
	python3 -B demo/demo.py live "$(DRAFT_ENDPOINT)" "$(DRAFT_MODEL)" "$(DRAFT_KEY_FILE)"

.PHONY: demo

demo:
	$(require_draft_settings)
	"$(CARGO)" build --bin openangel-agent
	python3 -B demo/demo.py interactive "$(DRAFT_ENDPOINT)" "$(DRAFT_MODEL)" "$(DRAFT_KEY_FILE)"

.PHONY: browser-check
browser-check:
	"$(CARGO)" build --bin openangel-agent
	PYTHONDONTWRITEBYTECODE=1 uv run --no-project --script demo/browser_check.py $(BROWSER_ARGS)

.PHONY: bento-check check-docs check-schemas check

bento-check:
	@test -d implementations/bento/node_modules || { echo 'Run make setup from the repository root first.' >&2; exit 1; }
	cd implementations/bento && pnpm exec tsc --noEmit && node --test

check-docs:
	PYTHONDONTWRITEBYTECODE=1 uv run --no-project --script scripts/test_proposal_checks.py
	PYTHONDONTWRITEBYTECODE=1 uv run --no-project --script scripts/check-docs.py

check-schemas:
	PYTHONDONTWRITEBYTECODE=1 uv run --no-project --script scripts/check-schemas.py

check: check-tools
	$(MAKE) lint
	$(MAKE) test
	$(MAKE) bento-check
	$(MAKE) deletion-check
	$(MAKE) test-claude-server
	$(MAKE) test-personal-check
	$(MAKE) retry-check
	$(MAKE) registration-check
	$(MAKE) sdk-check
	$(MAKE) vocabulary-check
	$(MAKE) https-lab-test
	$(MAKE) decidim-test
	$(MAKE) check-docs
	$(MAKE) check-schemas
