# syntax=docker/dockerfile:1

FROM ghcr.io/getzola/zola:v0.23.6@sha256:722c7af3c6a7c0ccc37f01d85d47ee3e8b53ea6399f2b7dd7f9b82af7624fd61 AS built

COPY . /homepage
WORKDIR /homepage
RUN ["/zola", "build"]

FROM scratch

COPY --from=built /homepage/public /homepage
CMD ["none"]
