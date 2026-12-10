// TAURI_BUILD=true triggers a static export (used for the desktop app bundle).
// The API routes under app/api are removed before this build runs, since the
// Tauri desktop app talks to the Rust commands in src-tauri instead.
//
// This config is plain JS (not .ts) on purpose: `next start` loads the config
// file at runtime and would need the `typescript` package to transpile a .ts
// one — but the production Docker image prunes dev dependencies, so TypeScript
// isn't present there. Keeping it as .mjs avoids any runtime transpilation.
const isTauriBuild = process.env.TAURI_BUILD === "true";

// Baseline hardening headers for the self-hosted server (web UI + API). The
// desktop bundle is a static export, where headers() doesn't apply — its CSP
// lives in src-tauri/tauri.conf.json. The CSP here only adds directives that
// can't break Next's inline bootstrap scripts.
const securityHeaders = [
  { key: "X-Content-Type-Options", value: "nosniff" },
  { key: "X-Frame-Options", value: "DENY" },
  { key: "Referrer-Policy", value: "no-referrer" },
  {
    key: "Content-Security-Policy",
    value: "frame-ancestors 'none'; object-src 'none'; base-uri 'self'; form-action 'self'",
  },
];

/** @type {import('next').NextConfig} */
const nextConfig = {
  ...(isTauriBuild ? { output: "export" } : {}),
  // Don't advertise the framework (X-Powered-By: Next.js) on the sync server.
  poweredByHeader: false,
  images: {
    unoptimized: true,
  },
  ...(isTauriBuild
    ? {}
    : {
        async headers() {
          return [{ source: "/:path*", headers: securityHeaders }];
        },
      }),
};

export default nextConfig;
