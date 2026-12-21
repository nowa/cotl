# Makefile for cotl and cotl.dev (MIT OR Apache-2.0)

CARGO       ?= $(if $(shell command -v rustup 2>/dev/null),rustup run stable cargo,cargo)
HUGO        ?= $(if $(shell command -v hugo 2>/dev/null),hugo,mise exec -- hugo)
PYTHON      ?= python3
NODE        ?= node
WASM_TARGET ?= wasm32-unknown-unknown
WASM_OUT    := site/static/wasm/cotl_wasm.wasm

.PHONY: all build test lint fmt wasm site serve verify editors install clean

all: build

build:
	$(CARGO) build --release -p cotl

test:
	$(CARGO) test --workspace

lint:
	$(CARGO) fmt --all -- --check
	$(CARGO) clippy --workspace --all-targets -- -D warnings
	$(NODE) --check site/assets/js/site.js
	$(NODE) --check site/assets/js/playground.js
	$(PYTHON) editors/queries.py

fmt:
	$(CARGO) fmt --all

wasm:
	$(CARGO) build --profile wasm -p cotl-wasm --target $(WASM_TARGET)
	mkdir -p $(dir $(WASM_OUT))
	cp target/$(WASM_TARGET)/wasm/cotl_wasm.wasm $(WASM_OUT)

site:
	$(HUGO) --source site --gc --cleanDestinationDir --panicOnWarning

serve:
	$(HUGO) server --source site --renderToMemory

verify: lint test wasm site
	$(PYTHON) tools/verify.py

editors:
	$(CARGO) build -p cotl --bin cotl -p cotl-core --example marks -p cotl-made --example files
	$(PYTHON) editors/check.py $(WITH)

install:
	$(CARGO) install --path cli

clean:
	$(CARGO) clean
	rm -rf site/public
