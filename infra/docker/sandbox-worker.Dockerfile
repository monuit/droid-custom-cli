# syntax=docker/dockerfile:1.6

FROM cgr.dev/chainguard/rust:latest AS build
WORKDIR /workspace

# Install build dependencies
RUN apk add --no-cache musl-dev pkgconfig openssl-dev && \
    cargo install just --locked && \
    rustup component add clippy rustfmt

# Cache dependencies
COPY Cargo.toml ./
COPY app-core/Cargo.toml app-core/
COPY app-sandbox/Cargo.toml app-sandbox/
RUN cargo fetch

# Build sandbox worker binary
COPY . .
RUN cargo build --release -p app-sandbox-worker

FROM gcr.io/distroless/cc-debian12
WORKDIR /app
COPY --from=build /workspace/target/release/app-sandbox-worker /app/sandbox-worker
ENTRYPOINT ["/app/sandbox-worker"]
