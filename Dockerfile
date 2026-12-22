# Bookworm on both sides keeps the glibc of the builder and the runtime the same.
FROM rust:1-slim-bookworm AS build
WORKDIR /app

# Compile dependencies against stub sources, so source edits reuse this layer.
COPY Cargo.toml Cargo.lock ./
RUN mkdir src \
    && echo 'fn main() {}' > src/main.rs \
    && touch src/lib.rs \
    && cargo build --release --locked \
    && rm -rf src

# content/ and assets/ are embedded at compile time with include_str!.
COPY . .
# COPY keeps host mtimes, which can be older than the stubs. Touch to force a rebuild.
RUN touch src/main.rs src/lib.rs && cargo build --release --locked

FROM gcr.io/distroless/cc-debian12:nonroot
COPY --from=build /app/target/release/dreach-docs /usr/local/bin/dreach-docs
USER 65532:65532
ENV PORT=8080 RUST_LOG=info
EXPOSE 8080
ENTRYPOINT ["/usr/local/bin/dreach-docs"]
