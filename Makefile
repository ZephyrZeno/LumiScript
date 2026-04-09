CARGO := cargo
CARGO_TOOLCHAIN :=

ifeq ($(OS),Windows_NT)
CARGO_TOOLCHAIN := +stable-x86_64-pc-windows-gnu
endif

CARGO_CMD := $(CARGO) $(CARGO_TOOLCHAIN)

.PHONY: build test check fmt run clean

build:
	$(CARGO_CMD) build --workspace

test:
	$(CARGO_CMD) test --workspace

check:
	$(CARGO_CMD) check --workspace

fmt:
	$(CARGO_CMD) fmt --all

run:
	$(CARGO_CMD) run -p lsc -- --help

clean:
	$(CARGO_CMD) clean
