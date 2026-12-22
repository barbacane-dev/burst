#!/bin/sh
# Pins the key the image's artifacts were signed with, unless one is set.
: "${BARBACANE_TRUSTED_PUBKEY:=$(cat /config/trusted.pub)}"
export BARBACANE_TRUSTED_PUBKEY
exec barbacane "$@"
