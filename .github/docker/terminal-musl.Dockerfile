# Build on musl so native dependencies use the same libc as Rust.
FROM alpine:3.22 AS build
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
RUN cargo install --locked wasm-pack --version 0.15.0
COPY . .
RUN cargo install --path utils/css/cli --locked

# Use Alpine's static OpenSSL, without changing the workspace dependency graph.
# An explicit target keeps target linking separate from host build tools.
RUN OPENSSL_STATIC=1 cargo build --locked --release \
    --target x86_64-unknown-linux-musl \
    --package terrazzo-terminal --bin terrazzo-terminal --features prod
RUN mkdir /out && \
    cp target/x86_64-unknown-linux-musl/release/terrazzo-terminal /out/ && \
    strip /out/terrazzo-terminal

FROM scratch AS executable
COPY --from=build /out/terrazzo-terminal /terrazzo-terminal
