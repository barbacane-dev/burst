## API Reference

Burst exposes a RESTful API for all messaging operations. The OpenAPI specification at `specs/burst-api.yaml` is the single source of truth for endpoints, request/response schemas, and Barbacane gateway configuration.

## Base URL

All API requests go through the Barbacane gateway. The base URL depends on your deployment:

```
https://gateway.example.com
```

Do not send requests directly to the Burst backend. The gateway handles authentication, rate limiting, and ACL enforcement before forwarding requests.

## Authentication

Every request carries a bearer token in the `Authorization` header:

```
Authorization: Bearer <token>
```

The token is one of:

- an access token Burst signed when a user signed in with a Burst account (see [Sign-in](#sign-in));
- a JWT from your identity provider, validated by Burst itself in `oidc` mode or by Barbacane's `oidc-auth` plugin behind the gateway (see [OIDC & SSO](../admin/oidc.md));
- an API key Burst issued to a bot (see [Bots and API Keys](../admin/bots-and-api-keys.md)).

## Pagination

All list endpoints use **cursor-based pagination** with UUIDv7 cursors. This provides stable results even when new items are created between page requests.

**Query parameters:**

| Parameter | Description |
|-----------|-------------|
| `cursor` | The `nextCursor` value from the previous response. Omit for the first page. |
| `limit` | Items per page. Defaults to 50, maximum 100. |

**Response envelope:**

```json
{
  "data": [ ... ],
  "pagination": {
    "nextCursor": "msg_018f3e..."
  }
}
```

When `nextCursor` is `null`, there are no more pages.

## Error Format

Burst returns errors as [RFC 9457 Problem Details](https://www.rfc-editor.org/rfc/rfc9457) objects:

```json
{
  "type": "urn:burst:error:not-found",
  "title": "Not Found",
  "status": 404,
  "detail": "Channel ch_018f3e... does not exist."
}
```

The `type` field is a stable URN you can match on programmatically. Common error types:

| URN | Status | Meaning |
|-----|--------|---------|
| `urn:burst:error:not-found` | 404 | The requested resource does not exist. |
| `urn:burst:error:validation` | 422 | The request body failed validation. |
| `urn:burst:error:invalid-credentials` | 401 | A sign-in was refused. |
| `urn:burst:error:forbidden` | 403 | You do not have permission for this action. |
| `urn:burst:error:conflict` | 409 | The resource already exists or the operation conflicts. |
| `urn:burst:error:rate-limited` | 429 | Too many requests. Retry after the indicated delay. |

## Endpoint Groups

The API is organized into the following groups. For full details on each endpoint, consult the OpenAPI spec.

### Sign-in

These need no token. The `/auth` routes are under `/api`, the `/.well-known` ones at the root.

| Method | Path | Description |
|--------|------|-------------|
| `POST` | `/auth/login` | Exchange a username, or email address, and password for an access token and a refresh token, in the body or, with `refreshTokenCookie`, as the `__Host-burst_refresh` HttpOnly cookie. |
| `POST` | `/auth/refresh` | Exchange the refresh token, from the body or the cookie, for new tokens. The old refresh token stops working; presented again, it ends the session. |
| `POST` | `/auth/logout` | End the session of a refresh token, from the body or the cookie, and remove the cookie. Its access tokens stop working at once. |
| `GET` | `/auth/bootstrap` | Whether the instance has no user yet, so the first admin can be created. |
| `POST` | `/auth/bootstrap` | Create the first admin and sign them in, given the setup token. Refused once the instance has a user. |
| `POST` | `/auth/invitation` | The role an invitation grants and when it expires, while it can be used. |
| `POST` | `/auth/register` | Create an account and sign it in: with an invitation's role, or as a member while registration is open. |
| `GET` | `/.well-known/openid-configuration` | Discovery document of Burst's token issuer. |
| `GET` | `/.well-known/jwks.json` | Public keys that verify Burst's access tokens. |

A refused sign-in answers `401` with `urn:burst:error:invalid-credentials`, whatever was wrong. After too many failed attempts for one username, sign-in answers `429` with `Retry-After`. See [`[auth.local]`](configuration.md#authlocal) for the settings.

### Channels

| Method | Path | Description |
|--------|------|-------------|
| `GET` | `/channels` | List channels you are a member of. |
| `POST` | `/channels` | Create a new channel. |
| `GET` | `/channels/{channelId}` | Get channel details. |
| `PATCH` | `/channels/{channelId}` | Update channel name, topic, or description. |
| `POST` | `/channels/{channelId}/join` | Join a public channel. |
| `POST` | `/channels/{channelId}/leave` | Leave a channel. |
| `GET` | `/channels/{channelId}/members` | List channel members. |

### Messages

| Method | Path | Description |
|--------|------|-------------|
| `GET` | `/channels/{channelId}/messages` | List messages in a channel. |
| `POST` | `/channels/{channelId}/messages` | Send a message. |
| `PATCH` | `/messages/{messageId}` | Edit a message. |
| `DELETE` | `/messages/{messageId}` | Delete a message (soft delete). |

### Threads

| Method | Path | Description |
|--------|------|-------------|
| `GET` | `/messages/{messageId}/replies` | List replies in a thread. |
| `POST` | `/messages/{messageId}/replies` | Reply to a message. |

### Reactions

| Method | Path | Description |
|--------|------|-------------|
| `POST` | `/messages/{messageId}/reactions` | Add a reaction. |
| `DELETE` | `/messages/{messageId}/reactions/{emoji}` | Remove a reaction. |

### Pins

| Method | Path | Description |
|--------|------|-------------|
| `GET` | `/channels/{channelId}/pins` | List pinned messages. |
| `POST` | `/messages/{messageId}/pin` | Pin a message. |
| `DELETE` | `/messages/{messageId}/pin` | Unpin a message. |

### Users

| Method | Path | Description |
|--------|------|-------------|
| `GET` | `/users/me` | Get your profile. |
| `PATCH` | `/users/me` | Update your display name or email. |
| `PUT` | `/users/me/avatar` | Set your picture from the image in the body (PNG, JPEG, GIF or WebP, at most 1 MiB); Burst keeps a 256-pixel square PNG. |
| `DELETE` | `/users/me/avatar` | Remove the picture you uploaded. |
| `GET` | `/users/{userId}/avatar` | A user's uploaded picture, the `avatarUrl` of their profile; the token may come as `access_token`. |
| `GET` | `/users/me/push-subscriptions` | List your devices that receive push notifications. |
| `POST` | `/users/me/push-subscriptions` | Subscribe this browser to your push notifications. |
| `DELETE` | `/users/me/push-subscriptions/{subscriptionId}` | Remove one of your devices from push notifications. |
| `GET` | `/push/key` | The key browsers subscribe to push with. |
| `PUT` | `/users/me/password` | Change your password, giving the current one; ends your other sessions. For Burst accounts. |
| `PUT` | `/users/me/status` | Set your custom status: text, emoji, optional expiry. |
| `DELETE` | `/users/me/status` | Clear your custom status. |
| `GET` | `/users/me/do-not-disturb` | Get your snooze and quiet hours. |
| `PUT` | `/users/me/do-not-disturb` | Replace your snooze and quiet hours. |
| `GET` | `/users/{userId}` | Get another user's profile. |
| `GET` | `/version` | The Burst release answering, and the version of this API it implements. |

### Search

| Method | Path | Description |
|--------|------|-------------|
| `GET` | `/search/messages` | Full-text and file-name search across messages you have access to, filterable by channel, author, date and attachment. |

### Files

| Method | Path | Description |
|--------|------|-------------|
| `POST` | `/channels/{channelId}/attachments` | Upload a file attachment. |
| `GET` | `/attachments/{attachmentId}` | Download a file. |

### Admin

| Method | Path | Description |
|--------|------|-------------|
| `GET` | `/admin/users` | List all users. |
| `PATCH` | `/admin/users/{userId}` | Update a user's role or status. |
| `PUT` | `/admin/users/{userId}/password` | Give a Burst account a new password and end its sessions. |
| `GET` | `/admin/invitations` | List the invitations still usable. |
| `POST` | `/admin/invitations` | Invite someone, with any role but admin, for 24 hours. The token is shown only in the response. |
| `DELETE` | `/admin/invitations/{invitationId}` | Revoke an invitation. |
| `GET` | `/admin/channels` | List all channels (including private). |
| `POST` | `/admin/channels` | Create a public or private channel without becoming a member. |
| `GET` | `/admin/channels/{channelId}` | Get any public or private channel, member or not. |
| `PATCH` | `/admin/channels/{channelId}` | Rename a channel, change its topic or description, archive or unarchive it; repeating an archive succeeds. |
| `DELETE` | `/admin/channels/{channelId}` | Delete a channel. |
| `GET` | `/admin/channels/{channelId}/group-bindings` | List the groups whose members the channel admits. |
| `POST` | `/admin/channels/{channelId}/group-bindings` | Bind a group to the channel, with a role; applied at once. |
| `GET` | `/admin/channels/{channelId}/group-bindings/{bindingId}` | Get one binding. |
| `PATCH` | `/admin/channels/{channelId}/group-bindings/{bindingId}` | Change the role a binding gives. |
| `DELETE` | `/admin/channels/{channelId}/group-bindings/{bindingId}` | Delete a binding and the memberships it alone granted. |
| `GET` | `/admin/channels/{channelId}/members` | List a channel's members and their roles. |
| `POST` | `/admin/channels/{channelId}/members` | Add a member or moderator; an existing member is a conflict. |
| `GET` | `/admin/channels/{channelId}/members/{userId}` | Get one member. |
| `PATCH` | `/admin/channels/{channelId}/members/{userId}` | Make a member a moderator, or a member again. |
| `DELETE` | `/admin/channels/{channelId}/members/{userId}` | Remove a member; the owner cannot be removed. |
| `GET` | `/admin/bots/{botId}` | Get one bot. |
| `GET` | `/admin/bots/{botId}/keys` | List a bot's live API keys, never the keys themselves. |
| `POST` | `/admin/bots/{botId}/keys` | Issue an API key; the response is the only time it is shown. |
| `GET` | `/admin/bots/{botId}/keys/{keyId}` | Get one API key. |
| `DELETE` | `/admin/bots/{botId}/keys/{keyId}` | Revoke an API key at once. |
| `GET` | `/admin/emojis/{emojiId}` | Get one custom emoji. |
| `GET` | `/admin/audit-log` | List audit log entries. |

The admin channel operations manage configuration (metadata, members, roles) and never return messages. Direct messages are not reachable through them.

## OpenAPI Spec

The full specification is available at `specs/burst-api.yaml` in the repository, and attached to each GitHub release as `burst-api-<version>.yaml`.

Operations that a declarative client such as the OpenTofu provider manages carry `x-burst-resource`, naming the resource and the operation's role (`create`, `read`, `update`, `delete`, `list`), as [ADR-017](../../adr/017-infrastructure-as-code.md) describes. A test fails when a marked resource cannot be read, can be created but not deleted, or splits its item operations across paths. You can use tools like [Swagger UI](https://swagger.io/tools/swagger-ui/) or [Redoc](https://redocly.com/redoc) to render an interactive version.

## See Also

- [WebSocket Events](websocket.md) for real-time communication.
- [OIDC & SSO](../admin/oidc.md) for authentication setup.
