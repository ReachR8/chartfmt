FROM rust:1-slim-bookworm AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY src/ ./src/
RUN cargo build --locked --release --bin chartfmt

FROM debian:bookworm-slim
LABEL org.opencontainers.image.source="https://github.com/ReachR8/chartfmt" \
      org.opencontainers.image.description="Format Helm charts while preserving Go template expressions and YAML values." \
      org.opencontainers.image.licenses="Apache-2.0"
RUN apt-get update && apt-get install -y --no-install-recommends git ca-certificates \
    && rm -rf /var/lib/apt/lists/*
COPY --from=build /src/target/release/chartfmt /usr/local/bin/chartfmt
WORKDIR /work
USER 65532:65532
ENTRYPOINT ["chartfmt"]
CMD ["--help"]
