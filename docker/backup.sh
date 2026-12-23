#!/bin/sh
# Backs up a Burst compose install into one archive: the database, dumped with
# pg_dump, and the files on the burst service's /var/lib/burst volume.
#
#   docker/backup.sh [archive]      # default: burst-backup-<UTC time>.tar
#
# COMPOSE_FILE names the compose files (default: the all-in-one install);
# COMPOSE the compose command (default: docker compose). Burst keeps running.
# The database is dumped before the files are read, so every attachment the
# dump records has its file in the archive. Files kept in S3 are not on the
# volume: back the bucket up with its provider's tools.
set -eu

here=$(cd "$(dirname "$0")" && pwd)
export COMPOSE_FILE="${COMPOSE_FILE:-$here/docker-compose.all-in-one.yaml}"
compose=${COMPOSE:-docker compose}
archive=${1:-burst-backup-$(date -u +%Y%m%dT%H%M%SZ).tar}

work=$(mktemp -d)
trap 'rm -r "$work"' EXIT

echo "Dumping the database..."
$compose exec -T postgres pg_dump -U burst -d burst --format=custom > "$work/database.dump"

echo "Reading the files volume..."
$compose run --rm --no-deps -T --entrypoint tar burst -C /var/lib/burst -cf - . > "$work/files.tar"

tar -C "$work" -cf "$archive" database.dump files.tar
echo "Backed up to $archive"
