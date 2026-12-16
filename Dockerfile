# syntax=docker/dockerfile:1

FROM rust:1.85-slim-bookworm AS builder

WORKDIR /src

COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY data ./data

RUN cargo build --release --locked -p takhrij-cli \
    && strip /src/target/release/takhrij

FROM debian:bookworm-slim AS runtime

LABEL org.opencontainers.image.title="takhrij" \
      org.opencontainers.image.description="Offline deterministic Rust linter and MCP server for Quran & hadith quotations, citation bounds, and Mawdu'at advisories." \
      org.opencontainers.image.source="https://github.com/codercor/takhrij" \
      org.opencontainers.image.licenses="MIT" \
      io.modelcontextprotocol.server.name="io.github.codercor/takhrij"

RUN useradd --system --uid 10001 --create-home --shell /usr/sbin/nologin takhrij

COPY --from=builder /src/target/release/takhrij /usr/local/bin/takhrij

USER takhrij
WORKDIR /home/takhrij

ENTRYPOINT ["takhrij"]
CMD ["mcp"]
