export PATH := $(HOME)/.cargo/bin:$(PATH)
CARGO ?= cargo

.PHONY: test fmt lint examples

test:
	"$(CARGO)" test --workspace

fmt:
	"$(CARGO)" fmt --all

lint:
	"$(CARGO)" fmt --all -- --check
	"$(CARGO)" clippy --workspace --all-targets -- -D warnings

examples:
	UPDATE_EXAMPLES=1 "$(CARGO)" test --test recorder lunch_examples_match_real_exchanges

.PHONY: recipient-check recipient-check-reference recipient-check-bento recipient-check-selftest

recipient-check:
	"$(CARGO)" build --workspace --bins
	./target/debug/openangel-recipient-check --work-dir target $(CHECK_ARGS) -- $(CMD)

recipient-check-reference:
	$(MAKE) recipient-check CMD=./target/debug/openangel-reference-recipient

DELIVERY_AGENT ?= implementations/bento

recipient-check-bento:
	$(MAKE) recipient-check CMD='node "$(DELIVERY_AGENT)/src/main.ts"'

recipient-check-selftest:
	"$(CARGO)" build --workspace --bins
	OA_TEST_AGENT="$(CURDIR)/target/debug/openangel-agent" "$(CARGO)" test -p openangel-conformance --test recipient -- --include-ignored --show-output --test-threads=8

.PHONY: serve

DATA_DIR ?= data

serve:
	"$(CARGO)" run --bin openangel-agent -- serve --data-dir "$(DATA_DIR)"

.PHONY: baseline

baseline:
	"$(CARGO)" build --release --bin openangel-agent
	python3 implementations/personal-agent/scripts/baseline.py

.PHONY: screens

screens:
	"$(CARGO)" build --bin openangel-agent
	python3 demo/screens.py

.PHONY: draft-live

DRAFT_ENDPOINT ?= http://127.0.0.1:18841/v1
DRAFT_MODEL ?= inkling-2-mini
DRAFT_KEY_FILE ?= $(HOME)/.local/share/t3-pi/inkling-api-key

draft-live:
	"$(CARGO)" build --bin openangel-agent
	python3 -B demo/draft_live.py "$(DRAFT_ENDPOINT)" "$(DRAFT_MODEL)" "$(DRAFT_KEY_FILE)"

.PHONY: claude-server test-claude-server

CLAUDE_KEY_FILE ?= $(HOME)/.local/share/openangel/claude-adapter.key

claude-server:
	python3 -B demo/claude_server.py --key-file "$(CLAUDE_KEY_FILE)"

test-claude-server:
	python3 -B -m unittest discover -s demo -p test_claude_server.py -v

.PHONY: demo-check

demo-check:
	"$(CARGO)" build --bin openangel-agent
	python3 -B demo/demo.py check

.PHONY: demo-live

demo-live:
	"$(CARGO)" build --bin openangel-agent
	python3 -B demo/demo.py live "$(DRAFT_ENDPOINT)" "$(DRAFT_MODEL)" "$(DRAFT_KEY_FILE)"

.PHONY: demo

demo:
	"$(CARGO)" build --bin openangel-agent
	python3 -B demo/demo.py interactive "$(DRAFT_ENDPOINT)" "$(DRAFT_MODEL)" "$(DRAFT_KEY_FILE)"

.PHONY: browser-check
browser-check:
	"$(CARGO)" build --bin openangel-agent
	uv run --no-project --script demo/browser_check.py $(BROWSER_ARGS)
