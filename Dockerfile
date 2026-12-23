FROM rust:1-slim-trixie AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates crates
# A panic must end one request, not the server.
ENV CARGO_PROFILE_RELEASE_PANIC=unwind
RUN cargo build --release --locked -p segfight-server

# GitHub's certificate is checked against roots built into the binary, so none are installed here.
# It runs as root because admin commands do too (`flyctl ssh console`) and share its files.
FROM debian:trixie-slim
COPY --from=build /src/target/release/segfight-server /usr/local/bin/
ENV SEGFIGHT_DB=/data/segfight.db SEGFIGHT_LISTEN=0.0.0.0:8080
VOLUME /data
EXPOSE 8080
CMD ["segfight-server", "serve"]
