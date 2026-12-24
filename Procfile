server: RUST_LOG=info,burst=debug,burst_server=debug cargo run --bin burst -- burst.toml
gateway: BARBACANE_ALLOW_INTERNAL_EGRESS=true BARBACANE_MAX_UPSTREAM_RESPONSE_BYTES="${BURST_STORAGE_MAX_EXPORT_SIZE:-104857600}" "${BARBACANE_BIN:-.barbacane/bin/barbacane}" serve --artifact burst-api.bca --listen 0.0.0.0:8080 --dev --allow-plaintext-upstream --max-body-size 10485760 --log-format pretty
ui: cd ui && npm run dev
