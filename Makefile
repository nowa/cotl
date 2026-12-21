# Thin bootstrap Makefile delegating repository tasks to `tasks.cotl` (MIT OR Apache-2.0)

CARGO  ?= $(if $(shell command -v rustup 2>/dev/null),rustup run stable cargo,cargo)
PYTHON ?= python3
COTL   := target/debug/cotl

.PHONY: all bootstrap build test lint fmt wasm site serve verify editors install clean

all: build

bootstrap:
	$(CARGO) build -p cotl --bin cotl

build:
	$(CARGO) build --release -p cotl

test: bootstrap
	CARGO="$(CARGO)" $(COTL) run tasks.cotl test

lint: bootstrap
	CARGO="$(CARGO)" $(COTL) run tasks.cotl lint

fmt: bootstrap
	CARGO="$(CARGO)" $(COTL) run tasks.cotl fmt

wasm: bootstrap
	CARGO="$(CARGO)" $(COTL) run tasks.cotl wasm

site: bootstrap
	CARGO="$(CARGO)" $(COTL) run tasks.cotl site

serve: bootstrap
	CARGO="$(CARGO)" $(COTL) run tasks.cotl serve

verify: bootstrap
	CARGO="$(CARGO)" $(COTL) run tasks.cotl verify

editors:
	$(CARGO) build -p cotl --bin cotl -p cotl-core --example marks -p cotl-made --example files
	$(PYTHON) editors/check.py $(WITH)

install:
	$(CARGO) install --path cli

clean:
	$(CARGO) clean
	rm -rf site/public
