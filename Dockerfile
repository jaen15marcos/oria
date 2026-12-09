# The one image: the binary and the built front end (spec 7.10). Build from the repository
# root: `docker build -t app .`. scripts/image-lint.sh holds this file to its rules and
# scripts/image-smoke.sh builds and drives the image.
#
# Base images are pinned by digest. The versions are the ones CI pins (.github/workflows/ci.yml).

# 1. The front end.
FROM node:22.24.0-bookworm-slim@sha256:bb1bfa8eeb0ecbb463fc52f1b689d147b73f53cc57ab6cf0d22eb27504e27070 AS web
WORKDIR /src/web
COPY web/package.json web/package-lock.json ./
RUN npm ci --no-fund --no-audit
COPY web/ ./
RUN npm run build

# 2. The binary.
FROM rust:1.100.1-slim-bookworm@sha256:e7e97f5b70b6b2ddad4aa07a235d2cf56863618ea254483aebf9e93fbac6f3bc AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates/ crates/
RUN cargo build --release --locked --bin app

# 3. What runs: the C library and certificates, no shell, no package manager.
FROM gcr.io/distroless/cc-debian12:nonroot@sha256:9dac0a79194e45a7da0158a9c6da57b217585af0786db3845d1f0ec1a0dd182f
COPY --from=build /src/target/release/app /app/app
COPY --from=web /src/web/dist/ /app/static/
ENV APP_BIND=0.0.0.0:8080
ENV APP_STATIC_DIR=/app/static
EXPOSE 8080
# The image's unprivileged user, as a number so a host can check it is not root.
USER 65532:65532
ENTRYPOINT ["/app/app"]
CMD ["web"]
