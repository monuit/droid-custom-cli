# syntax=docker/dockerfile:1.6

FROM rust:1.80-slim-bullseye AS build
WORKDIR /workspace

# Install build dependencies
RUN apt-get update && \
    apt-get install -y --no-install-recommends pkg-config libssl-dev && \
    rm -rf /var/lib/apt/lists/*

# Build sandbox worker binary
COPY . .
RUN cargo build --release -p app-sandbox-worker

FROM gcr.io/distroless/cc-debian12
WORKDIR /app
COPY --from=build /workspace/target/release/app-sandbox-worker /app/sandbox-worker
ENTRYPOINT ["/app/sandbox-worker"]
