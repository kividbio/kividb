# KiviDB built for the memory measurements, from a checkout of b21d8866 as the build context.
FROM rust:1.89-slim-bookworm AS build
WORKDIR /build
# Only the build inputs: the checkout's rust-toolchain.toml would replace the image's Rust 1.89.
COPY Cargo.toml Cargo.lock build.rs ./
COPY csrc ./csrc
COPY src ./src
# LSE atomics on arm64, as KiviDB's own image build does.
RUN if [ "$(uname -m)" = aarch64 ]; then export RUSTFLAGS="-C target-feature=+lse"; fi \
    && cargo build --release

FROM debian:trixie-slim
RUN apt-get update && apt-get install -y --no-install-recommends procps redis-tools python3 && rm -rf /var/lib/apt/lists/*
COPY --from=build /build/target/release/kividb /usr/local/bin/kividb
