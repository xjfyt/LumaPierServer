FROM rust:1.96.0-bookworm AS files
FROM debian:bookworm-slim
ARG BUILD_REVISION=local
ARG ROUTING_SHA256
LABEL org.opencontainers.image.title="LumaPierServer" \
      org.opencontainers.image.source="https://github.com/xjfyt/LumaPierServer" \
      io.lumapier.hbbs.routing-sha256="$ROUTING_SHA256" \
      org.opencontainers.image.revision="$BUILD_REVISION"
RUN apt-get update \
    && apt-get install -y --no-install-recommends libssl3 \
    && rm -rf /var/lib/apt/lists/*
COPY --from=files /etc/ssl/certs/ca-certificates.crt /etc/ssl/certs/
COPY --from=files /usr/share/zoneinfo /usr/share/zoneinfo
COPY --chmod=755 hbbs hbbr rustdesk-utils /usr/local/bin/
COPY --chmod=755 start.sh health.sh /usr/local/bin/
COPY --chmod=755 rustdesk-console /app/rustdesk-console
COPY conf /opt/defaults
WORKDIR /app
HEALTHCHECK --interval=15s --timeout=6s --start-period=15s --retries=3 CMD ["health.sh"]
ENTRYPOINT ["start.sh"]
