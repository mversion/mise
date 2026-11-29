# Build from the recipe-app folder:  docker build -f crates/mise-server/Dockerfile -t mise-server .
FROM rust:1-bookworm AS build
WORKDIR /src
COPY crates/mise-core ./crates/mise-core
COPY crates/mise-server ./crates/mise-server
RUN cd crates/mise-server && cargo build --release --locked

FROM debian:bookworm-slim
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates libssl3 \
 && rm -rf /var/lib/apt/lists/*
COPY --from=build /src/crates/mise-server/target/release/mise-server /usr/local/bin/mise-server
ENV MISE_DATA=/data MISE_PORT=8095
VOLUME /data
EXPOSE 8095
CMD ["mise-server"]
