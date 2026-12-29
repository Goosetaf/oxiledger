FROM rust:1.94-alpine AS builder

RUN apk add --no-cache \
    binaryen \
    build-base \
    curl \
    esbuild \
    musl-dev \
    && rustup target add wasm32-unknown-unknown

ARG DIOXUS_VERSION=0.7.12
ARG TAILWIND_VERSION=4.1.5
RUN arch="$(uname -m)" && \
    case "$arch" in \
      aarch64) dx_target="aarch64-unknown-linux-musl"; tw_arch="arm64" ;; \
      x86_64|amd64) dx_target="x86_64-unknown-linux-musl"; tw_arch="x64" ;; \
      *) echo "Unsupported arch: $arch" >&2; exit 1 ;; \
    esac && \
    curl -fsSL "https://github.com/dioxuslabs/dioxus/releases/download/v${DIOXUS_VERSION}/dx-${dx_target}.tar.gz" \
      | tar -xz -C /usr/local/bin && \
    curl -fsSL -o /usr/local/bin/tailwindcss \
      "https://github.com/tailwindlabs/tailwindcss/releases/download/v${TAILWIND_VERSION}/tailwindcss-linux-${tw_arch}-musl" && \
    chmod +x /usr/local/bin/dx /usr/local/bin/tailwindcss && \
    dx --version && tailwindcss --help >/dev/null

ENV NO_DOWNLOADS=1

WORKDIR /app
COPY Cargo.toml Cargo.lock Dioxus.toml ./

RUN wb_version="$(awk '/^name = .wasm-bindgen.$/{f=1;next} f && /^version = /{print substr($3, 2, length($3)-2); exit}' Cargo.lock)" && \
    arch="$(uname -m)" && \
    case "$arch" in \
      aarch64) wb_target="aarch64-unknown-linux-musl" ;; \
      x86_64|amd64) wb_target="x86_64-unknown-linux-musl" ;; \
      *) echo "Unsupported arch: $arch" >&2; exit 1 ;; \
    esac && \
    curl -fsSL "https://github.com/wasm-bindgen/wasm-bindgen/releases/download/${wb_version}/wasm-bindgen-${wb_version}-${wb_target}.tar.gz" \
      | tar -xz -C /tmp && \
    mv "/tmp/wasm-bindgen-${wb_version}-${wb_target}/wasm-bindgen" /usr/local/bin/wasm-bindgen && \
    rm -rf "/tmp/wasm-bindgen-${wb_version}-${wb_target}" && \
    wasm-bindgen --version

RUN mkdir src && echo "fn main() {}" > src/main.rs && \
    cargo fetch --locked && \
    server_cmd="$(dx print server-args --release --fullstack --locked --offline | grep '^env ')" && \
    client_cmd="$(dx print client-args --release --fullstack --locked --offline | grep '^env ')" && \
    test -n "$server_cmd" && test -n "$client_cmd" && \
    sh -c "$server_cmd" && \
    sh -c "$client_cmd" && \
    rm -rf src target/*/*/deps/oxiledger* target/*/*/.fingerprint/oxiledger-*

COPY src ./src/
COPY assets ./assets/
COPY migrations ./migrations/

RUN dx build --release --fullstack --debug-symbols=false --locked --offline && \
    test -s assets/styling/main.css && \
    mkdir -p /app/dist && \
    cp /app/target/dx/oxiledger/release/web/server /app/dist/oxiledger && \
    cp -a /app/target/dx/oxiledger/release/web/public /app/dist/public && \
    rm -rf /app/target

FROM scratch

WORKDIR /app

COPY --from=builder /etc/ssl /etc/ssl
COPY --from=builder /app/dist/oxiledger ./oxiledger
COPY --from=builder /app/dist/public ./public

ENV IP=0.0.0.0
ENV PORT=8080
ENV SSL_CERT_FILE=/etc/ssl/certs/ca-certificates.crt

ENTRYPOINT ["/app/oxiledger"]
