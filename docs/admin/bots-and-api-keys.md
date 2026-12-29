## Bots and API Keys

A bot is an account for a program: a CI job posting deployments, an alerting tool, or a declarative client such as an OpenTofu provider ([ADR-017](../../adr/017-infrastructure-as-code.md)). A bot authenticates with an **API key** that Burst issues, so it needs no account at the identity provider and works without the gateway.

## Creating a bot and a key

Admins and integrators create bots; only admins issue keys, since a key acts with its bot's role. In the admin panel, the **Bots** tab lists each bot's keys, issues new ones (showing the key once, to copy) and revokes them. The same through the API:

```bash
# 1. Create the bot (admin or integrator)
curl -X POST https://chat.example/api/admin/bots \
  -H "Authorization: Bearer $ADMIN_TOKEN" -H "Content-Type: application/json" \
  -d '{"username": "opentofu", "displayName": "OpenTofu"}'

# 2. Give it the role its work needs: admin, for a provider
curl -X PATCH https://chat.example/api/admin/users/usr_... \
  -H "Authorization: Bearer $ADMIN_TOKEN" -H "Content-Type: application/json" \
  -d '{"role": "admin"}'

# 3. Issue a key (admin)
curl -X POST https://chat.example/api/admin/bots/usr_.../keys \
  -H "Authorization: Bearer $ADMIN_TOKEN" -H "Content-Type: application/json" \
  -d '{"name": "opentofu-production", "expiresAt": "2027-12-31T00:00:00Z"}'
```

A bot's username takes lowercase letters, digits, underscores and hyphens, up to 64 characters.

The response to the last call is the only one that carries the key, in `secret`. Burst keeps only a hash, so a lost key cannot be recovered: issue a new one and revoke the old.

## Using a key

Send it as a bearer token:

```bash
curl https://chat.example/api/users/me -H "Authorization: Bearer burst_..."
```

The request acts as the bot, with the bot's role. Burst checks keys itself in both authentication modes, from any peer, since a key is one of its own records rather than a header a gateway sets. Behind Barbacane, the gateway accepts only tokens from the identity provider and refuses keys, so keys serve the standalone tier.

A key stops working when:

- it is revoked: `DELETE /api/admin/bots/{botId}/keys/{keyId}`, effective at once for requests, and within `websocket.session_check_secs` (30 seconds) for an open WebSocket;
- it reaches its `expiresAt`, when one was set;
- its bot is deactivated: `DELETE /api/admin/bots/{botId}`.

## Rotation

A bot may hold several keys. To rotate without downtime, issue the new key, move the client to it, then revoke the old one. `GET /api/admin/bots/{botId}/keys` lists the live keys with their `prefix` (the first characters, `burst_` and eight digits) and `lastUsedAt`, updated at most once a minute, so a key nobody uses any more stands out.

## Audit

Issuing and revoking keys is audit-logged, and every audited action taken with a key records it: the entry's `apiKeyId` names the key, beside the bot in `userId`. See [Audit Log](audit-log.md).
