FROM rust:1-slim-trixie AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates crates
# A panic must end one request, not the server.
ENV CARGO_PROFILE_RELEASE_PANIC=unwind
RUN cargo build --release --locked -p segfight-server

# GitHub's certificate is checked against roots built into the binary, so none are installed here.
FROM debian:trixie-slim
RUN useradd --system --no-create-home segfight
COPY --from=build /src/target/release/segfight-server /usr/local/bin/
ENV SEGFIGHT_DB=/data/segfight.db SEGFIGHT_LISTEN=0.0.0.0:8080
VOLUME /data
EXPOSE 8080
# A volume starts out as root's. Admin commands may run as root: SQLite gives the files it adds the
# database's owner.
CMD ["sh", "-c", "chown -R segfight:segfight /data && exec setpriv --reuid=segfight --regid=segfight --clear-groups --no-new-privs segfight-server serve"]
