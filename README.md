<div align="center">

# Burst

**Self-hosted team chat that stays focused: channels, threads, search and files, in one container beside PostgreSQL.**

[![CI](https://github.com/barbacane-dev/burst/actions/workflows/ci.yaml/badge.svg?branch=main)](https://github.com/barbacane-dev/burst/actions/workflows/ci.yaml)
[![Latest release](https://img.shields.io/github/v/release/barbacane-dev/burst?sort=semver)](https://github.com/barbacane-dev/burst/releases/latest)
[![License](https://img.shields.io/github/license/barbacane-dev/burst)](LICENSE)
[![Built on Barbacane](https://img.shields.io/badge/gateway-Barbacane-4f46e5)](https://barbacane.dev)

</div>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/channel-dark.webp">
  <img alt="A Burst channel: messages with reactions, a code block, a thread with four replies and a checklist, beside the list of channels with their unread counts" src="docs/images/channel.webp">
</picture>

## Why Burst

- **Messaging only.** Channels, direct messages, threads, search and files. No project boards, no video calls, no AI assistant.
- **Fully open source.** Apache-2.0, with no enterprise edition and no features held back.
- **Simple to run.** One container and PostgreSQL, files on a volume or in S3. Rust on the server, React in the browser.
- **Secured at the edge.** The [Barbacane](https://barbacane.dev) gateway in the image checks every request against Burst's OpenAPI spec, verifies sign-ins, applies rate limits and sets the security headers before Burst sees it.

Burst is pre-1.0: a minor version can change the API or the configuration, and the [changelog](CHANGELOG.md) says what to do when it does.

## Features

**Conversations**
- Public and private channels, direct messages and group conversations
- Threads, emoji reactions, pinned messages and `@mentions`
- Markdown with code blocks; edit or delete your own messages
- Files and images, kept on a volume or in S3
- Full-text search, filtered by person, date and attachments
- Unread counts and typing indicators, live over WebSocket

**Notifications**
- Per channel: every message, mentions only, or nothing
- Do not disturb and custom statuses
- An installable web app for desktop and phone, with push notifications delivered even when no Burst tab is open
- Light and dark themes

**People and access**
- Burst accounts with invitation links, or single sign-on through any OpenID Connect provider
- Profile pictures and display names
- Roles for admins, moderators, members, guests and bot integrators

**Running it**
- An admin panel for users, channels, invitations, the audit log and data exports
- Bots, API keys and incoming webhooks
- Prometheus metrics, OpenTelemetry traces and JSON logs
- Backup and restore scripts, and installs across several nodes
- A Helm chart and an [OpenTofu / Terraform provider](https://github.com/barbacane-dev/terraform-provider-burst)

<table>
  <tr>
    <td width="50%"><img alt="A thread open beside the channel, with four replies" src="docs/images/thread.webp"></td>
    <td width="50%"><img alt="Message search, with filters for person, date and attachments" src="docs/images/search.webp"></td>
  </tr>
  <tr>
    <td align="center">Threads</td>
    <td align="center">Search</td>
  </tr>
</table>

## Quick start

With Docker Compose or Podman Compose:

```bash
git clone --depth 1 --branch v0.5.0 https://github.com/barbacane-dev/burst  # x-release-please-version
cd burst
cp docker/.env.example docker/.env      # set POSTGRES_PASSWORD
docker compose -f docker/docker-compose.all-in-one.yaml up -d
docker compose -f docker/docker-compose.all-in-one.yaml logs burst | grep setup_token
```

Open http://localhost:8080, enter the setup token and create the first admin, then invite your team from the admin panel. The [Quick Start](docs/guide/quick-start.md) covers signing in with your identity provider instead, and opening Burst at another address over plain HTTP.

| Install | Guide |
|---------|-------|
| HTTPS, with your certificate | [HTTPS](docs/guide/https.md) |
| Files in S3 | [S3 Storage](docs/guide/s3-storage.md) |
| Kubernetes, with the Helm chart | [Kubernetes](docs/guide/kubernetes.md) |
| Several nodes | [Installs for Several Nodes](docs/guide/multi-node.md) |
| The bare binary, for development or a trusted network | [Without the Gateway](docs/guide/without-gateway.md) |
| Backups, restores and upgrades | [Backup, Restore and Upgrades](docs/guide/backup.md) |

The [documentation](docs/index.md) has the user guide, the admin guide and the API reference.

## Architecture

```
Browser ──▶ Barbacane (:8080) ─┬─ /api/*, /ws ──▶ Burst (:3000) ──▶ PostgreSQL
            sign-in, limits,   └─ /*          ──▶ Burst (web client)
            validation, headers                       │
                                                      └─▶ files: a volume, or S3 through Barbacane
```

The all-in-one image runs the gateway and Burst together; the installs for several nodes run them apart. Barbacane is configured from [`specs/burst-api.yaml`](specs/burst-api.yaml), so the spec that documents the API is the one the gateway enforces. The [ADRs](adr/) record the main design decisions.

| Crate | Role |
|-------|------|
| `burst` | Binary: command line and configuration |
| `burst-core` | Domain types, events and pure logic, no I/O |
| `burst-server` | HTTP handlers, database, WebSocket, file storage |

The web client in [`ui/`](ui/) uses React 19, Vite, Tailwind and TanStack Query.

## Development

You need Rust (stable), Node.js 20+, Docker or Podman, and [k6](https://grafana.com/docs/k6/) for the smoke tests.

```bash
make all    # the containers and the gateway artifact, then the gateway, the server and the UI
```

Open http://localhost:5173 and sign in as `alice` (admin) or `bob` (member), with any password.

| Target | Description |
|--------|-------------|
| `make services` | PostgreSQL, mock OIDC and RustFS in containers |
| `make gateway-compile` | Compile both Barbacane artifacts (API and S3 sidecar) |
| `make gateway` / `make server` / `make ui` | Run one process: Barbacane on :8080, Burst on :3000, Vite on :5173 |
| `make stop` | Stop the process set and free its ports |
| `make check` | Format, lint and test |
| `make lint-spec` | Lint the OpenAPI spec with vacuum, as CI does |
| `make smoke` | k6 smoke tests against the running stack |
| `make e2e` | Playwright browser tests against the running stack |

`make help` lists every target. [CONTRIBUTING.md](CONTRIBUTING.md) describes the workflow and what to run before opening a pull request.

## Contributing

Contributions are welcome. Start with [CONTRIBUTING.md](CONTRIBUTING.md) and the [`good first issue`](https://github.com/barbacane-dev/burst/labels/good%20first%20issue) label; questions and ideas go in [Discussions](https://github.com/barbacane-dev/burst/discussions). The [roadmap](ROADMAP.md) shows what comes next. Report security issues as [SECURITY.md](.github/SECURITY.md) describes, not in public issues.

## License

Burst is licensed under the [Apache License 2.0](LICENSE).
