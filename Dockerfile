# syntax=docker/dockerfile:1

FROM ghcr.io/getzola/zola:v0.23.6@sha256:722c7af3c6a7c0ccc37f01d85d47ee3e8b53ea6399f2b7dd7f9b82af7624fd61 AS homepage

COPY homepage /homepage
WORKDIR /homepage
RUN ["/zola", "build"]

FROM rust:1-trixie AS build

RUN apt-get update \
 && apt-get install -y --no-install-recommends nodejs npm \
 && rm -rf /var/lib/apt/lists/*

RUN --mount=type=cache,target=/usr/local/cargo/registry \
    cargo install cargo-leptos@0.3.11 --locked

WORKDIR /weaveling

COPY rust-toolchain.toml ./
RUN rustup toolchain install

COPY clients/web/package.json clients/web/package-lock.json clients/web/
RUN cd clients/web && npm ci

COPY . .

RUN cd clients/web && node js/build.mjs

RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/usr/local/cargo/git \
    --mount=type=cache,target=/weaveling/target \
    cargo leptos build --release --split --precompress --project weaveling \
 && test -s target/site/js/shell.js \
 && mkdir /built \
 && cp target/release/weaveling-instance /built/ \
 && cp -r target/site /built/site

FROM debian:trixie-slim

RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates curl \
 && rm -rf /var/lib/apt/lists/* \
 && useradd --system --uid 10001 --no-create-home weaveling

COPY --from=build /built/weaveling-instance /usr/local/bin/weaveling-instance
COPY --from=build /built/site /usr/share/weaveling/site
COPY deploy/compose.yaml deploy/Caddyfile deploy/weaveling.toml /usr/share/weaveling/deploy/
COPY --from=homepage /homepage/public /usr/share/weaveling/homepage

ENV NO_COLOR=1 \
    WEAVELING_LISTEN=0.0.0.0:3000 \
    WEAVELING_CLIENT_DIR=/usr/share/weaveling/site

USER weaveling
EXPOSE 3000
HEALTHCHECK --interval=5s --timeout=3s --start-period=60s --retries=3 \
    CMD curl -fsS -o /dev/null http://localhost:3000/api/service/health || exit 1

ENTRYPOINT ["weaveling-instance"]
