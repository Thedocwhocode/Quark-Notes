# syntax=docker/dockerfile:1
# Servidor de sincronização do Quark Notes (qn-sync-server).
# Build a partir da raiz do repositório:
#   docker build -f deploy/Dockerfile -t quark-notes-sync .

# ---------- 1. Compilação ----------
FROM rust:1.97-slim-bookworm AS build
WORKDIR /src

# O workspace inteiro precisa estar presente para o Cargo resolver os membros,
# mas só o servidor é compilado. O .dockerignore deixa de fora target/,
# node_modules/ e o frontend.
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
# Substitutos de pacotes sem manutenção, ligados por [patch.crates-io].
COPY compat ./compat
COPY apps/desktop/src-tauri ./apps/desktop/src-tauri

RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked -p qn-sync-server \
 && cp target/release/qn-sync-server /qn-sync-server

# ---------- 2. Imagem final ----------
FROM debian:bookworm-slim
# Usuário sem privilégios, sem shell de login e sem diretório próprio.
RUN useradd --system --uid 10001 --no-create-home --shell /usr/sbin/nologin quark
COPY --from=build /qn-sync-server /usr/local/bin/qn-sync-server

USER 10001
ENV QN_BIND=0.0.0.0:8787 \
    RUST_LOG=info
EXPOSE 8787

# O servidor encerra de forma limpa com SIGINT (Ctrl+C).
STOPSIGNAL SIGINT

# Checagem de saúde sem instalar curl: abre um socket com o bash e lê /health.
HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 \
  CMD ["bash", "-c", "exec 3<>/dev/tcp/127.0.0.1/8787 && printf 'GET /health HTTP/1.0\\r\\n\\r\\n' >&3 && grep -q '^ok' <&3"]

ENTRYPOINT ["/usr/local/bin/qn-sync-server"]
