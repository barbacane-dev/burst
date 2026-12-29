#!/bin/sh
# Restores an archive docker/backup.sh wrote: the database and the files on
# the burst service's /var/lib/burst volume become those of the backup.
#
#   docker/restore.sh <archive>
#
# COMPOSE_FILE and COMPOSE as for backup.sh. Burst is stopped for the restore
# and started again after it. The database may be empty, as after moving to
# a new PostgreSQL major version, or hold an install the backup replaces.
set -eu

archive=${1:?usage: docker/restore.sh <archive>}
here=$(cd "$(dirname "$0")" && pwd)
export COMPOSE_FILE="${COMPOSE_FILE:-$here/docker-compose.all-in-one.yaml}"
compose=${COMPOSE:-docker compose}

work=$(mktemp -d)
trap 'rm -r "$work"' EXIT
tar -C "$work" -xf "$archive" database.dump files.tar

echo "Stopping Burst..."
$compose stop burst
$compose up -d postgres
until $compose exec -T postgres pg_isready -U burst -q; do sleep 1; done

# One transaction: a restore that fails leaves the database as it was.
echo "Restoring the database..."
$compose exec -T postgres pg_restore -U burst -d burst --clean --if-exists --no-owner \
  --single-transaction < "$work/database.dump"

echo "Restoring the files volume..."
$compose run --rm --no-deps -T --entrypoint sh burst -c \
  'find /var/lib/burst -mindepth 1 -delete && tar -C /var/lib/burst -xf -' \
  < "$work/files.tar"

echo "Starting Burst..."
$compose up -d burst
echo "Restored $archive"
