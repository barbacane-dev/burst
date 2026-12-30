# Quick Start

Burst's default install is two containers: the all-in-one image, which runs the Barbacane gateway and Burst and serves the web client, and PostgreSQL. Files are kept on a volume. Every request goes through the gateway, which checks who is signed in and applies the rate limits, request validation and security headers ([ADR-018](https://github.com/barbacane-dev/burst/blob/main/adr/018-all-in-one-default-install.md)).

People sign in with Burst accounts, a username and a password, or with your organization's identity provider.

## What You Need

- A host with Docker Compose or Podman Compose.

## 1. Get the Compose File

```bash
git clone --depth 1 --branch v0.5.0 https://github.com/barbacane-dev/burst  # x-release-please-version
cd burst
cp docker/.env.example docker/.env
```

## 2. Configure

In `docker/.env`:

```bash
POSTGRES_PASSWORD=<a long random string>
```

Burst keeps the session in a cookie that browsers send over HTTPS, and to `http://localhost`. Until the instance serves [HTTPS](https.md), opening it at another address over plain HTTP needs:

```bash
BURST_AUTH_LOCAL_SECURE_COOKIE=false
```

`RUSTFS_ROOT_PASSWORD` and `S3_API_KEY` are only for files in S3.

## 3. Start

```bash
docker compose -f docker/docker-compose.all-in-one.yaml pull
docker compose -f docker/docker-compose.all-in-one.yaml up -d
curl -fsS http://localhost:3001/health/ready
```

Burst applies its database migrations at startup.

## 4. Create the First Admin

Open `http://<host>:8080`. A new instance opens the setup page, which asks for the setup token Burst logs at startup until the first admin exists:

```bash
docker compose -f docker/docker-compose.all-in-one.yaml logs burst | grep setup_token
```

Choose the admin's username and a password of at least 12 characters. Then invite the others from the admin panel ([Local Accounts](../admin/local-accounts.md)).

## Sign In With an Identity Provider

Instead of Burst accounts, people can sign in with an OpenID Connect provider: Keycloak, Authelia, Auth0, Okta and others. [OIDC & SSO](../admin/oidc.md) has the steps for each. With a provider set, Burst accounts are off: the gateway verifies the tokens of one issuer.

Create a public application at the provider (authorization code with PKCE, no client secret):

- **Redirect URI**: `http://<host>:8080/callback`, with the address users will open.
- **Audience**: the gateway accepts tokens whose `aud` includes `burst`. Naming the application `burst` gives that with providers that use the client ID as the audience; others take an API or audience named `burst`.
- **Groups**: a claim listing the user's groups or roles. A user in `admin` is a Burst administrator ([Role Mapping](../admin/oidc.md#role-mapping)).

Then, in `docker/.env`:

```bash
BURST_OIDC_ISSUER_URL=https://id.example.com/realms/burst   # your provider's issuer
BURST_OIDC_GROUPS_CLAIM=roles                                # the claim holding groups
OIDC_CLIENT_ID=burst                                         # the application's client ID
```

The image stops at startup with an error when only one of `BURST_OIDC_ISSUER_URL` and `OIDC_CLIENT_ID` is set. Each account is created at its first sign-in, with the role its groups give it.

## Next Steps

- **HTTPS**: mount a certificate and its key, and port 8080 serves HTTPS: [HTTPS](https.md). Behind a load balancer or a reverse proxy that terminates TLS, the image serves plain HTTP.
- **Backups**: `docker/backup.sh` and `docker/restore.sh`, in [Backup, Restore and Upgrades](backup.md).
- **Files in S3**: [S3 Storage](s3-storage.md).
- **More than one node**: [Installs for Several Nodes](multi-node.md).
- **Settings**: [Configuration Reference](../reference/configuration.md) and [Environment Variables](../reference/environment-variables.md).
