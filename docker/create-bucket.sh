#!/bin/sh
# Creates the S3 bucket Burst stores files in, when it does not exist yet.
# Reads BURST_S3_ENDPOINT, BURST_S3_BUCKET, BURST_S3_REGION,
# BURST_S3_ACCESS_KEY_ID and BURST_S3_SECRET_ACCESS_KEY, as the S3 sidecar does.
set -e

ENDPOINT="${BURST_S3_ENDPOINT:?BURST_S3_ENDPOINT is required}"
BUCKET="${BURST_S3_BUCKET:?BURST_S3_BUCKET is required}"
REGION="${BURST_S3_REGION:-us-east-1}"
ACCESS_KEY="${BURST_S3_ACCESS_KEY_ID:?BURST_S3_ACCESS_KEY_ID is required}"
SECRET_KEY="${BURST_S3_SECRET_ACCESS_KEY:?BURST_S3_SECRET_ACCESS_KEY is required}"

# RustFS requires x-amz-content-sha256; curl does not always send it with
# --aws-sigv4. UNSIGNED-PAYLOAD bypasses body hashing.
s3_curl() {
  curl --aws-sigv4 "aws:amz:${REGION}:s3" \
    -u "${ACCESS_KEY}:${SECRET_KEY}" \
    -H "x-amz-content-sha256: UNSIGNED-PAYLOAD" "$@"
}

echo "Waiting for S3 storage at ${ENDPOINT}..."
until curl -so /dev/null "${ENDPOINT}/"; do
  sleep 1
done

status=$(s3_curl -s -o /dev/null -w '%{http_code}' -I "${ENDPOINT}/${BUCKET}")
case "${status}" in
  200)
    echo "Bucket ${BUCKET} exists."
    ;;
  404)
    if ! s3_curl -sf -X PUT "${ENDPOINT}/${BUCKET}" -o /dev/null; then
      echo "Could not create bucket ${BUCKET}." >&2
      exit 1
    fi
    echo "Created bucket ${BUCKET}."
    ;;
  *)
    # An existing bucket the credentials cannot inspect, or another
    # endpoint's answer: leave it to the operator.
    echo "Bucket ${BUCKET}: the endpoint answered ${status}; not creating it." >&2
    ;;
esac
