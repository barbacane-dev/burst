## Audit Log

Burst records administrative actions in an audit log, giving you a tamper-evident trail of who did what and when.

## What Gets Logged

The audit log captures actions that change the security posture or structure of your workspace:

| Action | Description |
|--------|-------------|
| `user.created` | A Burst account was created: an admin by the first-run bootstrap or `burst admin create`, an account by an admin, or an account by an invitation or open registration (`via` names which: `bootstrap`, `cli`, `admin`, `invitation` or `registration`). |
| `invitation.created` | An admin invited someone, with a role. |
| `invitation.revoked` | An admin revoked an invitation. |
| `user.password_reset` | An admin gave a user a new password, ending the user's sessions. |
| `user.password_changed` | A user changed their own password, ending their other sessions. |
| `user.role_changed` | A user's role was promoted or demoted. |
| `user.deactivated` | A user account was deactivated. |
| `user.reactivated` | A user account was reactivated. |
| `channel.archived` | A channel was put into read-only mode. |
| `channel.unarchived` | A channel was restored from read-only mode. |
| `channel.deleted` | A channel and its messages were permanently deleted. |
| `channel.created` | An admin created a channel through the admin API. |
| `channel.updated` | An admin changed a channel's name, topic or description. The metadata lists the fields. |
| `channel.member_added` | An admin added a member or moderator to a channel. |
| `channel.member_role_changed` | An admin changed a member's role in a channel. |
| `channel.member_removed` | An admin removed a member from a channel. |
| `channel.group_binding_created` | An admin bound a group to a channel. |
| `channel.group_binding_changed` | An admin changed the role a group binding gives. |
| `channel.group_binding_deleted` | An admin deleted a group binding. |
| `api_key.created` | An admin issued an API key to a bot. |
| `api_key.revoked` | An admin revoked a bot's API key. |
| `export.requested` | A [data export](data-export.md) was started. The metadata holds its scope and channel. |
| `export.downloaded` | A data export archive was downloaded. |
| `export.deleted` | A data export and its archive were deleted. |

Each entry records:

- **Timestamp** of the action.
- **Actor** -- the user who performed it, and the API key they used, if any (`apiKeyId`; see [Bots and API Keys](bots-and-api-keys.md)).
- **Target** -- the user or channel affected.
- **Action** -- the specific operation.
- **Details** -- contextual data such as the previous and new role.

## Viewing in the Admin Panel

You can browse the audit log from the admin panel:

1. Open the admin panel at `/admin`.
2. Navigate to the **Audit Log** section.
3. Entries are shown in reverse chronological order (newest first).

You can filter by target type (user or channel) to narrow down the results.

## API

### List Audit Log Entries

```
GET /admin/audit-log
```

Returns a paginated list of audit log entries. Requires a valid JWT with the **admin** role.

**Query parameters:**

| Parameter | Type | Description |
|-----------|------|-------------|
| `cursor` | string | UUIDv7 of the last entry from the previous page. |
| `limit` | integer | Number of results per page (default: 50, max: 100). |
| `targetType` | string | Filter by target type: `user` or `channel`. |

**Example request:**

```bash
curl "https://gateway.example.com/admin/audit-log?targetType=user&limit=10" \
  -H "Authorization: Bearer $TOKEN"
```

**Example response:**

```json
{
  "items": [
    {
      "id": "018f3e7a-...",
      "userId": "usr_018f3e...",
      "action": "user.role_changed",
      "targetType": "user",
      "targetId": "018f4a...",
      "metadata": { "newRole": "moderator" },
      "createdAt": "2026-03-15T14:22:00Z",
      "apiKeyId": null
    }
  ],
  "cursor": "018f3e7a-..."
}
```

## Pagination

The audit log uses cursor-based pagination with UUIDv7 cursors, consistent with all other list endpoints in Burst. Pass the `nextCursor` value from the response as the `cursor` parameter in the next request to fetch the following page.

When `nextCursor` is `null`, you have reached the end of the list.

## Retention

Audit log entries are never automatically deleted. They persist for the lifetime of the database. If you need to manage storage, consider archiving old entries to external storage through periodic database exports.

## See Also

- [User Management](users.md) for the actions that generate user audit entries.
- [Channel Management](channels.md) for the actions that generate channel audit entries.
