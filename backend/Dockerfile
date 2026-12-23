FROM rust:1-slim-bookworm AS builder

RUN apt-get update && apt-get install -y --no-install-recommends \
    pkg-config \
    libssl-dev \
    ca-certificates \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /usr/src/app

COPY Cargo.toml Cargo.lock ./
COPY src ./src
COPY public ./public

RUN cargo build --release --bin jejakku-backend

FROM debian:bookworm-slim

RUN apt-get update && apt-get install -y --no-install-recommends \
    libssl3 \
    ca-certificates \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /app

COPY --from=builder /usr/src/app/target/release/jejakku-backend /app/jejakku-backend
COPY --from=builder /usr/src/app/public /app/public

RUN chmod 755 /app/jejakku-backend && chmod -R a+rX /app/public

ENV PORT=3000

CMD ["/app/jejakku-backend"]
