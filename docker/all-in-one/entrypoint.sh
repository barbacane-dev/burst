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

# HTTPS when a certificate and key are given: BURST_TLS_CERT and BURST_TLS_KEY,
# by default tls.crt and tls.key in /etc/burst/tls, the names a Kubernetes TLS
# secret uses. The gateway loads them again when they change. With either one
# given, both must be readable: the image does not fall back to plain HTTP.
TLS_CERT="${BURST_TLS_CERT:-/etc/burst/tls/tls.crt}"
TLS_KEY="${BURST_TLS_KEY:-/etc/burst/tls/tls.key}"
set --
if [ -n "${BURST_TLS_CERT:-}${BURST_TLS_KEY:-}" ] || [ -e "$TLS_CERT" ] || [ -e "$TLS_KEY" ]; then
  for file in "$TLS_CERT" "$TLS_KEY"; do
    if [ ! -r "$file" ]; then
      echo "error: HTTPS needs a certificate and its key; cannot read $file" >&2
      exit 1
    fi
  done
  set -- --tls-cert "$TLS_CERT" --tls-key "$TLS_KEY"
fi

# Sign-in. Without an identity provider (BURST_OIDC_ISSUER_URL unset), people
# sign in with Burst accounts and the gateway verifies the tokens Burst signs,
# from Burst's discovery document and JWKS. With one, Burst accounts are off:
# the gateway verifies one issuer per route.
if [ -z "${BURST_OIDC_ISSUER_URL:-}" ]; then
  if [ "${BURST_AUTH_LOCAL_ENABLED:-true}" = false ]; then
    echo "error: no identity provider is set (BURST_OIDC_ISSUER_URL) and Burst accounts are off (BURST_AUTH_LOCAL_ENABLED=false): nobody could sign in" >&2
    exit 1
  fi
  if [ -n "${BURST_WEB_OIDC_CLIENT_ID:-}" ]; then
    echo "error: the web client signs in with an identity provider (OIDC_CLIENT_ID) but the gateway has none (BURST_OIDC_ISSUER_URL): set both, or neither to sign in with Burst accounts" >&2
    exit 1
  fi
  export BURST_OIDC_ISSUER_URL=http://127.0.0.1:3000
  export BURST_OIDC_ISSUER_OVERRIDE="${BURST_AUTH_LOCAL_ISSUER:-urn:burst}"
  export BURST_OIDC_GROUPS_CLAIM=groups
else
  if [ "${BURST_AUTH_LOCAL_ENABLED:-false}" = true ]; then
    echo "error: Burst accounts (BURST_AUTH_LOCAL_ENABLED=true) and an identity provider (BURST_OIDC_ISSUER_URL) cannot both be on: the gateway verifies one issuer per route" >&2
    exit 1
  fi
  if [ -z "${BURST_WEB_OIDC_CLIENT_ID:-}" ]; then
    echo "error: an identity provider is set (BURST_OIDC_ISSUER_URL) but not the web client's ID at it (OIDC_CLIENT_ID)" >&2
    exit 1
  fi
  export BURST_AUTH_LOCAL_ENABLED=false
  : "${BURST_OIDC_ISSUER_OVERRIDE:=$BURST_OIDC_ISSUER_URL}"
  : "${BURST_OIDC_GROUPS_CLAIM:=roles}"
  export BURST_OIDC_ISSUER_OVERRIDE BURST_OIDC_GROUPS_CLAIM
fi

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
# Port 8080 speaks HTTPS when a certificate was given, plain HTTP otherwise.
# SIGHUP makes the gateway load the certificate and key again.
exec /usr/local/bin/barbacane serve \
  --artifact /etc/barbacane/burst-api.bca \
  --listen 0.0.0.0:8080 \
  --admin-bind off \
  --allow-plaintext-upstream \
  --max-body-size "${BURST_STORAGE_MAX_MESSAGE_SIZE:-26214400}" \
  "$@"
