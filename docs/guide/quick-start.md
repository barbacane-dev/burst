# Quick Start

Burst's default install is two containers: the all-in-one image, which runs the Barbacane gateway and Burst and serves the web client, and PostgreSQL. Files are kept on a volume. Every request goes through the gateway, which signs users in against your identity provider and applies the rate limits, request validation and security headers ([ADR-018](https://github.com/barbacane-dev/burst/blob/main/adr/018-all-in-one-default-install.md)).

## What You Need

- A host with Docker Compose or Podman Compose.
- An OpenID Connect identity provider where you can register an application: Keycloak, Authelia, Auth0, Okta and others. [OIDC & SSO](../admin/oidc.md) has the steps for each.

## 1. Register Burst With Your Identity Provider

Create a public application (authorization code with PKCE, no client secret):

- **Redirect URI**: `http://<host>:8080/callback`, with the address users will open.
- **Audience**: the gateway accepts tokens whose `aud` includes `burst`. Naming the application `burst` gives that with providers that use the client ID as the audience; others take an API or audience named `burst`.
- **Groups**: a claim listing the user's groups or roles. A user in `admin` is a Burst administrator ([Role Mapping](../admin/oidc.md#role-mapping)).

## 2. Get the Compose File

```bash
git clone --depth 1 --branch v0.3.0 https://github.com/barbacane-dev/burst  # x-release-please-version
cd burst
cp docker/.env.example docker/.env
```

## 3. Configure

In `docker/.env`:

```bash
POSTGRES_PASSWORD=<a long random string>
BURST_OIDC_ISSUER_URL=https://id.example.com/realms/burst   # your provider's issuer
BURST_OIDC_GROUPS_CLAIM=roles                                # the claim holding groups
OIDC_CLIENT_ID=burst                                         # the application's client ID
```

`RUSTFS_ROOT_PASSWORD` and `S3_API_KEY` are only for files in S3.

## 4. Start

```bash
docker compose -f docker/docker-compose.all-in-one.yaml pull
docker compose -f docker/docker-compose.all-in-one.yaml up -d
curl -fsS http://localhost:3001/health/ready
```

Burst applies its database migrations at startup.

## 5. Sign In

Open `http://<host>:8080` and sign in. Your account is created at the first sign-in, with the role your groups give it.

## Next Steps

- **HTTPS**: the image listens on plain HTTP, port 8080. Serve it over HTTPS by terminating TLS in front of it, at a load balancer or a reverse proxy; the gateway inside still applies every rule.
- **Backups**: `docker/backup.sh` and `docker/restore.sh`, in [Backup, Restore and Upgrades](backup.md).
- **Files in S3**: [S3 Storage](s3-storage.md).
- **More than one node**: [Installs for Several Nodes](multi-node.md).
- **Settings**: [Configuration Reference](../reference/configuration.md) and [Environment Variables](../reference/environment-variables.md).
