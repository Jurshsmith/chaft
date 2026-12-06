FROM rust:bookworm AS build
WORKDIR /src
COPY . .
RUN cargo build --locked --release -p chaft-invite-redemption

FROM debian:bookworm-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends gosu util-linux \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd --system --gid 10001 chaft \
    && useradd --system --uid 10001 --gid chaft --no-create-home --shell /usr/sbin/nologin chaft
COPY --from=build /src/target/release/chaft-invite-redemption /usr/local/bin/
COPY --chmod=0755 apps/chaft-invite-redemption/docker-entrypoint.sh /usr/local/bin/
EXPOSE 8787
ENTRYPOINT ["/usr/local/bin/docker-entrypoint.sh"]
