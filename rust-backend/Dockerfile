FROM rust:1.99.1-slim-bookworm AS builder
WORKDIR /src/rust-backend
COPY . /src/
RUN --mount=type=secret,id=proxy_ca \
    if [ -f /run/secrets/proxy_ca ]; then export CARGO_HTTP_CAINFO=/run/secrets/proxy_ca SSL_CERT_FILE=/run/secrets/proxy_ca; fi; \
    cargo +1.99.1 build --locked --release -p snail-api --bin snail-api

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/* && \
    groupadd -r snail && useradd -r -g snail -m snail && mkdir -p /var/lib/snail && chown snail:snail /var/lib/snail
COPY --from=builder /src/rust-backend/target/release/snail-api /usr/local/bin/snail-api
USER snail
WORKDIR /var/lib/snail
ENV SNAIL_LISTEN=0.0.0.0:3000
ENV DATABASE_URL=sqlite:///var/lib/snail/snail.db
EXPOSE 3000
CMD ["snail-api"]
