#!/bin/sh
set -e

# Burst, the S3 sidecar and RustFS are loopback or private-network upstreams;
# the plugin SSRF guard blocks that egress unless this is set.
export BARBACANE_ALLOW_INTERNAL_EGRESS=true

# Barbacane holds a relayed response whole, up to this many bytes, so it must
# fit the largest export Burst builds; the storage sidecar's request limit
# must fit it too, since exports are stored through it.
MAX_EXPORT_SIZE="${BURST_STORAGE_MAX_EXPORT_SIZE:-104857600}"
export BARBACANE_MAX_UPSTREAM_RESPONSE_BYTES="$MAX_EXPORT_SIZE"

# The key the image's artifacts were signed with, unless one is set.
: "${BARBACANE_TRUSTED_PUBKEY:=$(cat /etc/barbacane/trusted.pub)}"
export BARBACANE_TRUSTED_PUBKEY

# ── 1. Generate runtime env.js ───────────────────────────────────────────────
/etc/burst/env.sh

# ── 2. Upload SPA to S3 (directly to RustFS) ────────────────────────────────
/etc/burst/upload-spa.sh

# ── 3. Create the file bucket when files go to S3 through the sidecar ───────
if [ "${BURST_STORAGE_BACKEND:-gateway}" = gateway ]; then
  /etc/burst/create-bucket.sh
fi

# ── 4. Start background services ────────────────────────────────────────────
/usr/local/bin/barbacane serve \
  --artifact /etc/barbacane/burst-s3.bca \
  --listen 127.0.0.1:8081 \
  --admin-bind off \
  --allow-plaintext-upstream \
  --max-body-size "$MAX_EXPORT_SIZE" &

RUST_LOG="${RUST_LOG:-info}" /usr/local/bin/burst /etc/burst/burst.toml &

# ── 5. Wait for Burst to be ready before starting the public gateway ────────
echo "Waiting for Burst API..."
until curl -sf http://127.0.0.1:3001/health/live >/dev/null 2>&1; do
  sleep 1
done

# ── 6. Start public gateway (PID 1, receives signals) ──────────────────────
exec /usr/local/bin/barbacane serve \
  --artifact /etc/barbacane/burst-api.bca \
  --listen 0.0.0.0:8080 \
  --admin-bind off \
  --allow-plaintext-upstream \
  --max-body-size 10485760
