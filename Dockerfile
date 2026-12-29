# syntax=docker/dockerfile:1
# Build stage
FROM rust:bookworm AS builder

WORKDIR /src

# Cache dependency builds by copying manifests first.
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates

RUN cargo build --release --locked --bin taskcode \
    && strip target/release/taskcode || true

# Runtime stage
FROM debian:bookworm-slim

ARG VERSION=dev
LABEL org.opencontainers.image.title="TASK CODE" \
      org.opencontainers.image.description="Fast terminal coding agent" \
      org.opencontainers.image.source="https://github.com/RealTask/Task-Code" \
      org.opencontainers.image.version="${VERSION}" \
      org.opencontainers.image.licenses="MIT"

RUN apt-get update \
    && apt-get install -y --no-install-recommends \
        bash \
        ca-certificates \
        git \
        less \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --create-home --uid 10001 --shell /bin/bash taskcode

COPY --from=builder /src/target/release/taskcode /usr/local/bin/taskcode

USER taskcode
WORKDIR /workspace

# Mount your project at /workspace and pass your API key with -e.
ENTRYPOINT ["taskcode"]
