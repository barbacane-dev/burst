# Backup, Restore and PostgreSQL Upgrades

For the all-in-one install (`docker/docker-compose.all-in-one.yaml`), one command backs up everything Burst keeps and one command restores it: the PostgreSQL database and the files on the `burstdata` volume.

## Backup

```bash
docker/backup.sh
```

This writes `burst-backup-<UTC time>.tar` in the current folder, or the file named as its argument. The archive holds `database.dump` (`pg_dump`, custom format) and `files.tar` (the volume mounted at `/var/lib/burst`: uploads, custom emoji and export archives).

Burst keeps running. The database is dumped before the files are read, so every attachment the dump records has its file in the archive; a file uploaded during the backup may be in the archive without its message, which does no harm.

To back up every night at 03:00, from the folder holding the checkout:

```cron
0 3 * * * cd /srv/burst && docker/backup.sh /srv/backups/burst-$(date +\%a).tar
```

## Restore

```bash
docker/restore.sh burst-backup-20261223T030000Z.tar
```

The restore stops Burst, replaces the database in one transaction (a restore that fails leaves it as it was), replaces the files on the volume, and starts Burst again. The database can be empty, as after a PostgreSQL major upgrade, or hold an install the backup replaces.

## Settings

Both scripts read:

| Variable | Default | Use |
|----------|---------|-----|
| `COMPOSE_FILE` | `docker/docker-compose.all-in-one.yaml` | The compose files of the install, separated by `:` |
| `COMPOSE_PROJECT_NAME` | from the first compose file's folder | Set it when the install was started with `-p` |
| `COMPOSE` | `docker compose` | Another compose command, such as `podman-compose` |

## Files in S3

With `docker/docker-compose.all-in-one.s3.yaml`, files are in the bucket, not on the volume: the archive holds the database, and the bucket is backed up with its provider's tools (versioning, replication or a copy with an S3 client). Set `COMPOSE_FILE` to both files so the scripts find the install:

```bash
COMPOSE_FILE=docker/docker-compose.all-in-one.yaml:docker/docker-compose.all-in-one.s3.yaml docker/backup.sh
```

The multi-service install (`docker/docker-compose.yaml`) keeps its files in RustFS, and its Burst image has no shell for the scripts to use. Back its database up with `pg_dump`:

```bash
docker compose -f docker/docker-compose.yaml exec -T postgres \
  pg_dump -U burst -d burst --format=custom > burst.dump
```

## PostgreSQL Major Versions

The compose files pin PostgreSQL's major version (`postgres:17`). A minor update keeps the data as it is:

```bash
docker compose -f docker/docker-compose.all-in-one.yaml pull postgres
docker compose -f docker/docker-compose.all-in-one.yaml up -d postgres
```

A major version cannot read another's data, so moving to the next one is a backup and a restore into a new volume. From 17 to 18:

1. Back up: `docker/backup.sh`.
2. Stop the install: `docker compose -f docker/docker-compose.all-in-one.yaml stop`.
3. In the compose file, set the image to `postgres:18` and mount a new volume at `/var/lib/postgresql`, where PostgreSQL 18 keeps its data (in a `18/docker` folder below it), and declare it:

   ```yaml
   services:
     postgres:
       image: postgres:18
       volumes:
         - pgdata18:/var/lib/postgresql

   volumes:
     pgdata18:
     burstdata:
   ```

4. Start the new database, empty: `docker compose -f docker/docker-compose.all-in-one.yaml up -d postgres`.
5. Restore: `docker/restore.sh <the archive from step 1>`.
6. Once Burst runs with its data, remove the old volume. `docker volume ls` lists it, named after the project: `docker_pgdata` for an install started from the checkout's root.

PostgreSQL 18 started on a 17 volume, by changing only the image, stops at once and logs "This is usually the result of upgrading the Docker image without upgrading the underlying database". The data is left as it was: go back to `postgres:17`, or follow the steps above.
