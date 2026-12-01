FROM docker.io/library/rust:1.98.1-bookworm AS build
WORKDIR /build
COPY Cargo.toml Cargo.lock ./
COPY assets ./assets
COPY src ./src
RUN cargo build --locked --release

FROM docker.io/library/debian:bookworm-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates fonts-dejavu-core python3 \
    && rm -rf /var/lib/apt/lists/* \
    && install -d -o 65532 -g 65532 -m 0750 /var/lib/sroster
COPY --from=build /build/target/release/sroster-api /usr/local/bin/sroster-api
COPY tools /opt/sroster/tools
ENV SROSTER_BIND=0.0.0.0:8001 \
    SROSTER_DB=/var/lib/sroster/sroster.sqlite3
WORKDIR /var/lib/sroster
USER 65532:65532
EXPOSE 8001
ENTRYPOINT ["/usr/local/bin/sroster-api"]
