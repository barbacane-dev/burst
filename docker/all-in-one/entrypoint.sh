#!/bin/sh
set -e

# Burst, the S3 sidecar and its storage are loopback or private-network
# upstreams; the plugin SSRF guard blocks that egress unless this is set.
export BARBACANE_ALLOW_INTERNAL_EGRESS=true

# Barbacane holds a relayed response whole, up to this many bytes, so it must
# fit the largest export Burst builds; the storage sidecar's request limit
# must fit it too, since exports are stored through it.
MAX_EXPORT_SIZE="${BURST_STORAGE_MAX_EXPORT_SIZE:-104857600}"
export BARBACANE_MAX_UPSTREAM_RESPONSE_BYTES="$MAX_EXPORT_SIZE"

# The key the image's artifacts were signed with, unless one is set.
: "${BARBACANE_TRUSTED_PUBKEY:=$(cat /etc/barbacane/trusted.pub)}"
export BARBACANE_TRUSTED_PUBKEY

# Files go to the volume at /var/lib/burst unless BURST_STORAGE_BACKEND is
# gateway: then to S3, through the storage sidecar. Matches burst.toml.
STORAGE_BACKEND="${BURST_STORAGE_BACKEND:-local}"

# ── 1. With S3 storage: create the bucket, start the storage sidecar ────────
if [ "$STORAGE_BACKEND" = gateway ]; then
  /etc/burst/create-bucket.sh
  /usr/local/bin/barbacane serve \
    --artifact /etc/barbacane/burst-s3.bca \
    --listen 127.0.0.1:8081 \
    --admin-bind off \
    --allow-plaintext-upstream \
    --max-body-size "$MAX_EXPORT_SIZE" &
fi

# ── 2. Start Burst ──────────────────────────────────────────────────────────
RUST_LOG="${RUST_LOG:-info}" /usr/local/bin/burst /etc/burst/burst.toml &

# ── 3. Wait for Burst to be ready before starting the public gateway ────────
echo "Waiting for Burst API..."
until curl -sf http://127.0.0.1:3001/health/live >/dev/null 2>&1; do
  sleep 1
done

# ── 4. Start public gateway (PID 1, receives signals) ──────────────────────
exec /usr/local/bin/barbacane serve \
  --artifact /etc/barbacane/burst-api.bca \
  --listen 0.0.0.0:8080 \
  --admin-bind off \
  --allow-plaintext-upstream \
  --max-body-size 10485760
