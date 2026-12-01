FROM rust:1.85-bookworm AS builder
WORKDIR /app
ARG BIN=ah-api
COPY Cargo.toml Cargo.toml
COPY crates crates
COPY apps apps
RUN cargo build --release -p ${BIN}

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/*
ARG BIN=ah-api
COPY --from=builder /app/target/release/${BIN} /usr/local/bin/app
ENV RUST_LOG=info
ENTRYPOINT ["/usr/local/bin/app"]
