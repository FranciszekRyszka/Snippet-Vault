# SnipVault sync server — the existing Next.js web app, containerized.
#
# It serves the same /api/snippets CRUD the desktop app already speaks, backed
# by a SQLite file under /app/data (mount a volume there to persist it). Set
# SNIPVAULT_TOKEN to require a bearer token on every /api request.

# ---- Build stage: install deps (incl. native better-sqlite3) and build -------
# Base image pinned by digest (Dependabot bumps it); tag kept for readability.
FROM node:26-slim@sha256:d1bc497dd8ceb2b022365a924f667bca16d1cfe64079911ede70f426a8346818 AS builder
WORKDIR /app

# Toolchain needed to compile the better-sqlite3 native addon.
RUN apt-get update \
  && apt-get install -y --no-install-recommends python3 make g++ \
  && rm -rf /var/lib/apt/lists/*

# Node 25+ no longer bundles corepack, so install pnpm (same major as CI) from npm.
RUN npm install -g pnpm@11.5.3

# Install with the committed lockfile for reproducible builds. pnpm-workspace.yaml
# carries the onlyBuiltDependencies allowlist, without which a non-interactive
# install errors (ERR_PNPM_IGNORED_BUILDS) on better-sqlite3's native addon.
COPY package.json pnpm-lock.yaml pnpm-workspace.yaml ./
RUN pnpm install --frozen-lockfile

# Build the server bundle (API routes included — TAURI_BUILD is left unset).
COPY . .
RUN pnpm build

# Drop dev dependencies but keep the compiled native module and `next`, which
# `next start` needs at runtime (both live in "dependencies").
RUN pnpm prune --prod

# ---- Runtime stage: minimal image that runs `next start` ---------------------
FROM node:26-slim@sha256:d1bc497dd8ceb2b022365a924f667bca16d1cfe64079911ede70f426a8346818 AS runner
WORKDIR /app

ENV NODE_ENV=production
ENV PORT=3000

# Harden the runtime image:
# - apply Debian security updates published after the base image was built
#   (the pinned digest only moves when Dependabot bumps it);
# - remove npm/npx (and corepack, if present): the server never runs them, and
#   npm's bundled dependencies are the image's main source of CVEs.
# The SQLite file lives in /app/data; declared as a volume so data survives
# rebuilds.
RUN apt-get update \
 && apt-get upgrade -y --no-install-recommends \
 && rm -rf /var/lib/apt/lists/* \
 && rm -rf /usr/local/lib/node_modules/npm /usr/local/lib/node_modules/corepack \
    /usr/local/bin/npm /usr/local/bin/npx /usr/local/bin/corepack \
 && mkdir -p /app/data && chown -R node:node /app
VOLUME /app/data

COPY --from=builder --chown=node:node /app/node_modules ./node_modules
COPY --from=builder --chown=node:node /app/.next ./.next
COPY --from=builder --chown=node:node /app/public ./public
COPY --from=builder --chown=node:node /app/package.json ./package.json
COPY --from=builder --chown=node:node /app/next.config.mjs ./next.config.mjs

USER node
EXPOSE 3000

# Start Next.js directly rather than via `pnpm serve`. Going through pnpm would
# trigger its pre-run "verify deps" check, which — because node_modules was
# pruned to prod-only — tries to reinstall/purge at startup and aborts without a
# TTY (ERR_PNPM_ABORTED_REMOVE_MODULES_DIR_NO_TTY), crash-looping the container.
# Invoking the Next binary skips pnpm entirely (it isn't in the runtime image).
# `-H 0.0.0.0` binds all interfaces so the server is reachable across the LAN;
# the port comes from $PORT (3000).
CMD ["node_modules/.bin/next", "start", "-H", "0.0.0.0"]
