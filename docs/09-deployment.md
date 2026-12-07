# 09 — Deployment & Infrastructure

## 1. Topologi Dev (docker-compose)

```
docker-compose up
├─ web        : SvelteKit (adapter-node)      → http://localhost:5173 (dev: vite)
├─ api        : Rust Axum                       → http://localhost:8080
├─ postgres   : PostgreSQL 16                   → localhost:5432
├─ minio      : opsional (`--profile s3`)       → http://localhost:9001
└─ (sisi host) ffmpeg/ffprobe ada di dalam image api
```

Default tanpa MinIO: storage driver `local` — file audio di volume `apistorage`
(mount `/data/storage` di container api). Aktifkan MinIO dengan profile `s3`
+ set `S3_*` di `.env` root.

`docker-compose.yml` (sketsa):

```yaml
services:
  postgres:
    image: postgres:16-alpine
    environment: { POSTGRES_USER: app, POSTGRES_PASSWORD: dev, POSTGRES_DB: transcribe }
    volumes: [pgdata:/var/lib/postgresql/data]
    healthcheck: { test: ["CMD-SHELL","pg_isready -U app"], interval: 5s, retries: 10 }

  minio:
    profiles: ["s3"]
    image: minio/minio
    command: server /data --console-address ":9001"
    environment: { MINIO_ROOT_USER: dev, MINIO_ROOT_PASSWORD: devdevdev }
    volumes: [miniodata:/data]
    ports: ["9000:9000","9001:9001"]

  api:
    build: { context: ., dockerfile: Dockerfile.api }
    environment:
      DATABASE_URL: postgres://app:dev@postgres:5432/transcribe
      STORAGE_DRIVER: ${STORAGE_DRIVER:-}
      STORAGE_LOCAL_ROOT: /data/storage
      S3_ENDPOINT: ${S3_ENDPOINT:-}
      S3_BUCKET: ${S3_BUCKET:-}
      S3_ACCESS_KEY: ${S3_ACCESS_KEY:-}
      S3_SECRET_KEY: ${S3_SECRET_KEY:-}
      GROQ_API_KEY: ${GROQ_API_KEY}
      JWT_SECRET: ${JWT_SECRET}
      CORS_ALLOWED_ORIGINS: http://localhost:5173
    volumes: [apistorage:/data/storage]
    depends_on: { postgres: { condition: service_healthy } }
    ports: ["8080:8080"]

  web:
    build: { context: ., dockerfile: Dockerfile.web }
    environment:
      PUBLIC_API_URL: http://localhost:8080/api/v1
    depends_on: [api]
    ports: ["5173:3000"]

volumes: { pgdata: {}, apistorage: {}, miniodata: {} }
```

## 2. Container Images (multi-stage, kecil)

`Dockerfile.api` (sketsa):

```dockerfile
FROM rust:1-slim-bookworm AS build
WORKDIR /app
COPY apps/api/ .
RUN cargo build --release

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ffmpeg ca-certificates \
 && rm -rf /var/lib/apt/lists/*
COPY --from=build /app/target/release/transcribe-api /usr/local/bin/
ENV RUST_LOG=info
USER 1000
EXPOSE 8080
ENTRYPOINT ["transcribe-api"]
```

> Catatan build: gunakan `cargo-chef` untuk layer caching di CI (dari 8 menit → <2 menit).
> Base build & runtime harus satu release Debian — pin keduanya (`rust:1-slim-bookworm`
> + `debian:bookworm-slim`). Tag `rust:1-slim` tanpa pin pernah rebase ke trixie
> (glibc 2.38+) → binary crash di runtime bookworm: `GLIBC_2.38 not found`.

`Dockerfile.web`: `node:22-slim` → `pnpm build` → jalankan `node build` (adapter-node), non-root, healthcheck `wget /healthz`.

## 3. Production (rekomendasi MVP: 1 VPS atau Fly.io)

```
Internet → Cloudflare (DNS, cache statis)
        → Caddy (auto-TLS) ─┬─ /api/*  → api:8080 (2 replica)
                            └─ /*      → web:3000
Postgres: Fly Postgres / Neon (managed, PITR)
Storage : Cloudflare R2 (S3-API, egress gratis — cocok untuk audio)
```

| Var lingkungan prod (contoh) | Nilai |
|---|---|
| `DATABASE_URL` | dari managed PG |
| `S3_ENDPOINT` / `S3_BUCKET` | R2 endpoint + bucket `transcribe-audio` |
| `JWT_SECRET`, `GROQ_API_KEY` | dari secret manager (fly secrets / systemd-creds) |
| `CORS_ALLOWED_ORIGINS` | `https://app.transcribeai.example` |
| `WORKER_CONCURRENCY` | 4–8 (sesuai rate-limit tier Groq) |
| `RUST_LOG` | `info,tower_http=warn` |

> VPS kecil tanpa S3: biarkan `STORAGE_DRIVER=local` (default) — audio tersimpan di
> volume `apistorage` milik VPS. Konsekuensi: file tidak ikut backup database,
> dan pindah server = salin manual `/var/lib/docker/volumes/*apistorage*`.

Skala berikutnya → lihat §8 dok 02 (pisahkan `--role worker`, antrean Redis).

## 4. CI/CD — GitHub Actions

`.github/workflows/ci.yml` (sketsa):

```yaml
name: CI
on: { push: { branches: [main] }, pull_request: {} }
jobs:
  api:
    runs-on: ubuntu-latest
    services:
      postgres: { image: postgres:16, env: {POSTGRES_USER: ci, POSTGRES_PASSWORD: ci, POSTGRES_DB: ci},
                  options: >- --health-cmd pg_isready --health-interval 5s --health-retries 10 }
    steps:
      - uses: actions/checkout@v4
      - uses: dtolnay/rust-toolchain@stable
        with: { components: "rustfmt, clippy" }
      - uses: Swatinem/rust-cache@v2
        with: { workspaces: "apps/api" }
      - run: cargo fmt --all -- --check
        working-directory: apps/api
      - run: cargo clippy --all-targets -- -D warnings
        working-directory: apps/api
      - run: cargo sqlx prepare --check          # pastikan query ter-compile-check
        working-directory: apps/api
      - run: cargo test
        working-directory: apps/api
        env: { DATABASE_URL: postgres://ci:ci@localhost/ci, GROQ_API_KEY: test, JWT_SECRET: ci-secret-ci-secret-ci-secret-1234 }
  web:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - uses: pnpm/action-setup@v4
      - run: pnpm install --frozen-lockfile
        working-directory: apps/web
      - run: pnpm check && pnpm lint && pnpm test
        working-directory: apps/web
      - run: pnpm build
        working-directory: apps/web
```

Deploy (CD): tag `v*` → build & push image ke GHCR → deploy Fly.io / watchtower di VPS. Release notes otomatis via Release-drafter.

## 5. Environment Matrix

| Env | Frontend | API | DB | Storage | Catatan |
|---|---|---|---|---|---|
| local | vite dev (5173) | cargo run (8080) | docker pg | MinIO | hot reload |
| ci | build saja | test + clippy | service pg | MinIO ephemeral? → testcontainers | Groq via wiremock |
| staging | image | image | managed | R2 folder `stg/` | data dummy, di-wipe mingguan |
| prod | image | 2+ replica | managed + PITR | R2 | backup + monitoring |

## 6. Monitoring & Ops Runbook

- **Health**: `/health` (liveness), `/ready` (DB+storage) — dipakai probe container/load balancer.
- **Log**: JSON stdout → dikumpulkan (Fly log / Loki); simpan 30 hari.
- **Metrik manual MVP**: satu dashboard (uptime + queue depth query SQL) — atau Grafana v1.1.
- **Alert**: ping eksternal (Better Stack) ke `/ready` tiap 1 mnt; alert jika queue > 50 job 15 menit.
- **Runbook** (ringkas):
  - Groq down (5xx massal) → job auto-backoff; jika >30 mnt, matikan worker (`WORKER_CONCURRENCY=0` deploy) dan nyalakan ulang setelah pulih; job reaper otomatis antre ulang.
  - DB penuh → purge `transcript_events`, aktifkan `purge_soft_deleted()`.
  - Migrasi berbahaya → backup snapshot dulu (`pg_dump`), migrasi di maintenance window, `migrate` forward-only dengan `--dry-run` review.

## 7. Backup

| Komponen | Frekuensi | Retensi |
|---|---|---|
| Postgres (managed PITR) | kontinu | 7 hari point-in-time |
| pg_dump mingguan ke R2 | mingguan | 4 snapshot |
| Audio (R2 versioning) | otomatis | 30 hari (selaras retensi) |
