# TASK CODE development and release helpers.
# Run `make` or `make help` to see the available targets.

CARGO ?= cargo
PREFIX ?= $(HOME)/.local
BINDIR ?= $(PREFIX)/bin
VERSION := $(shell sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)
TARGET := $(shell rustc -vV 2>/dev/null | sed -n 's/^host: //p')
DIST_DIR ?= dist

.PHONY: help all build release test fmt fmt-check clippy check install uninstall completions dist verify-release clean docker package

help:
	@echo "TASK CODE $(VERSION) — make targets"
	@echo ""
	@echo "  make build        Debug build of the taskcode binary"
	@echo "  make release      Optimized release build"
	@echo "  make test         Run the workspace test suite"
	@echo "  make fmt          Format the workspace"
	@echo "  make fmt-check    Check formatting"
	@echo "  make clippy       Lint with clippy (-D warnings)"
	@echo "  make check        fmt-check + clippy + test"
	@echo "  make install      Build release and install to $(BINDIR)"
	@echo "  make uninstall    Remove the installed binary and completions"
	@echo "  make completions  Generate shell completions into $(DIST_DIR)/completions"
	@echo "  make dist         Build a local release archive and SHA256SUMS"
	@echo "  make package      Build .deb, .rpm and .apk (requires nfpm)"
	@echo "  make verify-release Verify dist/ against SHA256SUMS"
	@echo "  make docker       Build the Docker image taskcode:$(VERSION)"
	@echo "  make clean        Remove build artifacts"

all: check release

build:
	$(CARGO) build --workspace

release:
	$(CARGO) build --workspace --release --locked

test:
	$(CARGO) test --workspace --locked

fmt:
	$(CARGO) fmt --all

fmt-check:
	$(CARGO) fmt --all -- --check

clippy:
	$(CARGO) clippy --workspace --all-targets --locked -- -D warnings

check: fmt-check clippy test

install: release
	@mkdir -p "$(BINDIR)"
	@cp target/release/taskcode "$(BINDIR)/taskcode"
	@chmod 755 "$(BINDIR)/taskcode"
	@echo "Installed $(BINDIR)/taskcode (v$(VERSION))"
	@echo "Add $(BINDIR) to your PATH if it is not there already."

uninstall:
	@rm -f "$(BINDIR)/taskcode" "$(BINDIR)/.taskcode.new"
	@rm -f "$${XDG_DATA_HOME:-$$HOME/.local/share}/bash-completion/completions/taskcode"
	@rm -f "$$HOME/.zsh/completions/_taskcode"
	@rm -f "$${XDG_CONFIG_HOME:-$$HOME/.config}/fish/completions/taskcode.fish"
	@echo "Removed taskcode from $(BINDIR) and shell completion directories."

completions: release
	@mkdir -p "$(DIST_DIR)/completions"
	@for shell in bash zsh fish powershell elvish; do \
		target/release/taskcode completions $$shell > "$(DIST_DIR)/completions/taskcode.$$shell"; \
	done
	@echo "Wrote completions to $(DIST_DIR)/completions"

dist: release
	@mkdir -p "$(DIST_DIR)"
	@name="taskcode-v$(VERSION)-$(TARGET)"; \
	stage="$(DIST_DIR)/$$name"; \
	rm -rf "$$stage"; \
	mkdir -p "$$stage"; \
	cp target/release/taskcode "$$stage/taskcode"; \
	cp README.md LICENSE config.example.toml "$$stage/"; \
	tar -czf "$(DIST_DIR)/$$name.tar.gz" -C "$(DIST_DIR)" "$$name"; \
	rm -rf "$$stage"; \
	( cd "$(DIST_DIR)" && sha256sum "$$name.tar.gz" > SHA256SUMS ); \
	echo "Wrote $(DIST_DIR)/$$name.tar.gz and $(DIST_DIR)/SHA256SUMS"

package: release
	@command -v nfpm >/dev/null 2>&1 || { echo "nfpm is required (https://nfpm.goreleaser.com)"; exit 1; }
	@mkdir -p "$(DIST_DIR)"
	@cp target/release/taskcode "$(DIST_DIR)/taskcode"
	@ARCH=$$(uname -m | sed 's/x86_64/amd64/; s/aarch64/arm64/') VERSION="$(VERSION)" \
		nfpm pkg --config packaging/nfpm.yaml --target "$(DIST_DIR)" --packager deb
	@ARCH=$$(uname -m | sed 's/x86_64/amd64/; s/aarch64/arm64/') VERSION="$(VERSION)" \
		nfpm pkg --config packaging/nfpm.yaml --target "$(DIST_DIR)" --packager rpm
	@ARCH=$$(uname -m) VERSION="$(VERSION)" \
		nfpm pkg --config packaging/nfpm.yaml --target "$(DIST_DIR)" --packager apk
	@echo "Wrote packages to $(DIST_DIR)"

verify-release:
	@sh scripts/verify-release.sh "$(DIST_DIR)" "$(VERSION)"

docker:
	docker build --build-arg VERSION=$(VERSION) -t taskcode:$(VERSION) -t taskcode:latest .

clean:
	$(CARGO) clean
	rm -rf "$(DIST_DIR)"
