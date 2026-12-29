#!/bin/sh
# Writes env.js, the SPA's runtime configuration, from the OIDC_* and
# LOCAL_ACCOUNTS environment variables. BURST_ENV_JS is where it goes: the
# all-in-one image serves the SPA from /usr/share/burst/html, the nginx image
# from /usr/share/nginx/html.
#
# LOCAL_ACCOUNTS=true shows the sign-in form for Burst accounts (ADR-015); off
# by default, since behind a gateway they sign in only with Burst as the
# gateway's issuer. OPEN_REGISTRATION=true offers to create an account, for an
# instance whose registration is open.
set -eu

target="${BURST_ENV_JS:-/usr/share/burst/html/env.js}"

cat > "$target" <<JS
window.__BURST_ENV__ = {
  OIDC_AUTHORITY: "${OIDC_AUTHORITY:-}",
  OIDC_CLIENT_ID: "${OIDC_CLIENT_ID:-}",
  OIDC_REDIRECT_URI: "${OIDC_REDIRECT_URI:-}",
  OIDC_SCOPE: "${OIDC_SCOPE:-}",
  LOCAL_ACCOUNTS: "${LOCAL_ACCOUNTS:-false}",
  OPEN_REGISTRATION: "${OPEN_REGISTRATION:-false}",
};
JS
