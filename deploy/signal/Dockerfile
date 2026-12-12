FROM rust:1.96.0-bookworm AS builder
WORKDIR /signal
ENV CARGO_NET_GIT_FETCH_WITH_CLI=true CARGO_NET_RETRY=4 \
    CARGO_PROFILE_RELEASE_LTO=false CARGO_PROFILE_RELEASE_CODEGEN_UNITS=16
RUN set -eu; \
    revision=3b905ff041acaabfb4f003794afff35028abc288; \
    git init -q; \
    git fetch --no-tags --depth=1 https://github.com/dockers-x/rustdesk-server.git "$revision"; \
    git checkout -q --detach FETCH_HEAD; \
    test "$(git rev-parse HEAD)" = "$revision"; \
    git submodule update --init --depth=1 -- libs/hbb_common; \
    test "$(git -C libs/hbb_common rev-parse HEAD)" = 69cea8dafee147848ae88702029f4bf7df7224c3
COPY denials.patch /tmp/denials.patch
ARG ROUTING_SHA256
RUN set -eu; \
    git apply /tmp/denials.patch; \
    printf '%s  src/routing_auth.rs\n' "$ROUTING_SHA256" | sha256sum -c -; \
    cargo test --release --locked -p hbbs --lib connection_authorization_tests; \
    cargo build --release --locked -p hbbs --bin hbbs

FROM scratch
COPY --from=builder /signal/target/release/hbbs /hbbs
