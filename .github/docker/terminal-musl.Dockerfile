# Build on musl so native dependencies use the same libc as Rust.
FROM alpine:3.25 AS build
RUN apk add --no-cache \
    bash binaryen build-base ca-certificates cmake curl git linux-headers \
    openssl-dev openssl-libs-static perl pkgconf protobuf-dev

ENV CARGO_HOME=/usr/local/cargo \
    RUSTUP_HOME=/usr/local/rustup \
    PATH=/usr/local/cargo/bin:$PATH
RUN curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | \
    sh -s -- -y --profile minimal --default-toolchain none

WORKDIR /src
COPY rust-toolchain.toml ./
RUN rustup show active-toolchain
COPY .github/scripts/install-wasm-pack.sh /tmp/install-wasm-pack.sh
RUN bash /tmp/install-wasm-pack.sh
COPY . .
RUN cargo install --path utils/css/cli --locked

# Use Alpine's static OpenSSL, without changing the workspace dependency graph.
# An explicit target keeps target linking separate from host build tools.
ARG RUST_TARGET
RUN OPENSSL_STATIC=1 cargo build --locked --release \
    --target "$RUST_TARGET" \
    --package terrazzo-terminal --bin terrazzo-terminal --features prod
RUN mkdir /out && \
    cp "target/$RUST_TARGET/release/terrazzo-terminal" /out/ && \
    strip /out/terrazzo-terminal

FROM scratch AS executable
COPY --from=build /out/terrazzo-terminal /terrazzo-terminal
