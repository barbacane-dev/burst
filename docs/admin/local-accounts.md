## Local Accounts

Burst signs people in with a username and password of its own, with no
identity provider needed. Local accounts and [OIDC & SSO](oidc.md) work side by
side: both give the same kind of user, and the rest of Burst does not tell them
apart.

Local accounts are enabled by default. The settings are in
[`[auth.local]`](../reference/configuration.md#authlocal).

## The First Admin

A new instance has no user. Create its first admin in either of two ways.

**From the web client.** While the instance has no user, the sign-in page
opens the setup page instead: the setup token, a username, an optional
display name and email address, and a password. The admin it creates is
signed in.

**From the API.** While the instance has no user, the bootstrap endpoint
creates one, as an admin, and signs them in. It asks for the setup token,
which the setup page sends too.

Unless `auth.local.setup_token` (or `BURST_AUTH_LOCAL_SETUP_TOKEN`) sets one,
Burst generates a setup token at each start and, while the instance has no
user, logs it:

```bash
docker compose logs burst | grep setup_token
```

```bash
curl -X POST https://chat.example.com/api/auth/bootstrap \
  -H 'Content-Type: application/json' \
  -d '{"setupToken": "burst_st_…", "username": "alice", "password": "correct horse battery", "displayName": "Alice", "email": "alice@example.com"}'
```

A wrong setup token answers `401`. `GET /api/auth/bootstrap` answers
`{"available": true}` while the bootstrap is open. Once the instance has any
user, including one who signed in through an identity provider, the bootstrap
answers `409`.

Each instance generates its own token, so instances sharing a database need
`setup_token` set. Set it too when the logs are not at hand, or when a
deployment tool creates the instance.

**From the command line.** `burst admin create` creates an admin whether or not
the instance has users, which also recovers an instance whose admins cannot
sign in. It reads the database from the same configuration as the server, and
the password from standard input:

```bash
printf '%s' "$PASSWORD" | burst admin create --username alice --email alice@example.com
```

In the all-in-one container:

```bash
printf '%s' "$PASSWORD" | docker compose exec -T burst \
  burst admin create --config /etc/burst/burst.toml --username alice
```

| Flag | Description |
|------|-------------|
| `--username` | Required. Lowercase letters, digits, `_` and `-`, up to 64 characters |
| `--display-name` | Name shown to others; the username when absent |
| `--email` | Email address, which also signs in |
| `--config` | Configuration file; as for the server, Burst otherwise reads `burst.toml` and the `BURST_*` variables |

Both record a `user.created` entry in the [audit log](audit-log.md).

## Creating an Account

An admin creates an account with a password and any role, admin included,
from the Users tab of the admin panel: a username, an optional display name
and email address, the password and the role. Then they give the person the
password, who signs in with the username, or the email address. From the API:

```bash
curl -X POST https://chat.example.com/api/admin/users \
  -H "Authorization: Bearer $ADMIN_TOKEN" -H 'Content-Type: application/json' \
  -d '{"username": "dana", "password": "correct horse battery", "role": "member", "displayName": "Dana Scully"}'
```

Without `role`, the account is a member. A username or an email address
another user has answers `409`. The [audit log](audit-log.md) records the
account and the admin who created it, without the password.

## Invitations

An admin invites someone to create an account, with any role but admin, from
the Invitations tab of the admin panel: it shows the link to send, once, with
a button to copy it, and the invitations still usable, each with a button to
revoke it. The person who opens the link sees the role it grants, chooses a
username and a password, and is signed in. From the API:

```bash
curl -X POST https://chat.example.com/api/admin/invitations \
  -H "Authorization: Bearer $ADMIN_TOKEN" -H 'Content-Type: application/json' \
  -d '{"role": "member", "note": "for Dana"}'
```

The response carries the invitation's token, shown only then. Send the link
`https://chat.example.com/invite#<token>`: the token after `#` never reaches a
server, so no access log records it. The invitation works once, within 24
hours. Creating the account with it (`POST /api/auth/register`) gives the
account the invitation's role and signs it in.

`GET /api/admin/invitations` lists the invitations still usable, without their
tokens, and `DELETE /api/admin/invitations/{invitationId}` revokes one. Both
the invitation and its use are recorded in the [audit log](audit-log.md).

## Open Registration

With `auth.local.open_registration` (or `BURST_AUTH_LOCAL_OPEN_REGISTRATION`)
set to `true`, anyone who reaches the instance creates a member account
without an invitation, from the sign-up link on the login page. It is off by
default. Behind Barbacane, each client address may register 10 times a minute.

## Passwords

A password has at least 12 characters, with no rules on what they are. Burst
stores an Argon2id hash of it, never the password.

## Signing In

The web client offers the username and password form when Burst's own
accounts are enabled: Burst hands the client that setting in `/env.js` as
`LOCAL_ACCOUNTS`, from `auth.local.enabled`. It signs in with the refresh token
as the cookie, refreshes the session a minute before its access token expires
and after a request answered `401`, and resumes the session in a new tab or
after a restart of the browser. Tabs take turns refreshing, since each refresh
replaces the cookie.

`POST /api/auth/login` takes a username, or an email address, and the password,
and returns an access token and a refresh token. A sign-in with an `@` is an
email address, since no Burst account's username has one, and no user can take
another's email address. Every refused sign-in gets the same answer, whether
the username exists or not.

- The **access token** lasts 15 minutes. Send it as `Authorization: Bearer`.
- The **refresh token** gets a new pair from `POST /api/auth/refresh`. Each
  refresh replaces the refresh token. Presented again within a minute of that
  refresh, as by two tabs refreshing at once or by a client retrying after a
  lost answer, the replaced token gets the same new one. Presented later,
  Burst ends the session, since only a copy of the token could do that.
- `POST /api/auth/logout` ends the session. Its access tokens stop working at
  once, and its open WebSockets close within `websocket.session_check_secs`
  (30 seconds).

A browser keeps the refresh token where no script on the page can read it: a
sign-in or bootstrap with `"refreshTokenCookie": true` hands it out as the
`__Host-burst_refresh` cookie, `HttpOnly`, `SameSite=Strict` and `Secure`, and
leaves it out of the response body. Refresh and sign-out read the cookie when
their body is `{}`, a refresh replaces it, and sign-out removes it. The
`__Host-` prefix makes browsers accept the cookie only from Burst's own host
over HTTPS, so a site on another subdomain cannot set one in its place. The
gateway passes it to the refresh and sign-out operations only.

Browsers send a `Secure` cookie over HTTPS; Chrome and Firefox also send it to
`http://localhost`. To serve Burst over plain HTTP otherwise, set
`auth.local.secure_cookie` to `false`: the cookie is then `burst_refresh`,
without `Secure`, sent only to `/api/auth`.

A session ends when its refresh token goes 7 days unused. Deactivating a user
ends all their sessions, and closes their open WebSockets within
`websocket.session_check_secs`; reactivating the account does not bring the
sessions back.

## Changing Your Password

A Burst account changes its own password in **Settings**, or with
`PUT /api/users/me/password`, giving its current password:

```bash
curl -X PUT https://chat.example.com/api/users/me/password \
  -H "Authorization: Bearer $ACCESS_TOKEN" -H 'Content-Type: application/json' \
  -d '{"currentPassword": "correct horse battery", "newPassword": "a different horse battery"}'
```

The new password follows the same rules as any other. Every other session of
the account ends, so a password someone else learned stops keeping them signed
in: their access tokens stop working at once, and their open WebSockets close
within `websocket.session_check_secs`. The session the change came from goes
on. A wrong current password answers `403` and counts as a failed sign-in to
the account, so a stolen access token gets no more guesses than a sign-in. The
change is recorded in the [audit log](audit-log.md) without the passwords.

## Resetting a Password

An admin gives a Burst account a new password from the Users tab of the admin
panel, or with `PUT /api/admin/users/{userId}/password`:

```bash
curl -X PUT https://chat.example.com/api/admin/users/usr_…/password \
  -H "Authorization: Bearer $ADMIN_TOKEN" -H 'Content-Type: application/json' \
  -d '{"password": "a different horse battery"}'
```

The password follows the same rules as any other. Every session of the
account ends, so its access tokens stop working at once and its open
WebSockets close within `websocket.session_check_secs`, and the reset is
recorded in the [audit log](audit-log.md) without the password. Bots sign in
with API keys, and an account an identity provider created signs in there, so
neither takes a password. An admin who cannot sign in recovers the instance
with `burst admin create`.

## Failed Sign-Ins

After 5 failed sign-ins to one account within 15 minutes, further attempts
answer `429` until the 15 minutes have passed. Sign-ins by the account's
username and by its email address count together. Burst counts an attempt as
soon as it starts, so attempts made at the same time get no more guesses than
the limit. A login that names no account is counted the same way, so a refusal
does not tell whether the account exists. Behind Barbacane, the gateway also
allows 20 sign-in attempts a minute per client address.

Each sign-in returns a `deviceToken`, which the web client keeps and sends with
its next sign-in. A sign-in that sends the token an earlier sign-in to the same
account returned counts its failures apart, against the same limit: someone
failing to sign in to an account from elsewhere does not lock out the devices
its owner signed in from in the last 90 days. The token grants nothing by
itself. It is signed with Burst's signing key, so every instance sharing the
database accepts it.

Burst checks as many passwords at once as the host has CPUs; each check holds
about 19 MiB. Sign-ins past that wait for their turn.

## Behind a Gateway

Burst serves the public key of its access tokens at `/.well-known/jwks.json`,
and a discovery document at `/.well-known/openid-configuration`. Barbacane's
`oidc-auth` verifies Burst's tokens with Burst as the issuer, configured on
the gateway process:

```bash
# Burst's address, as the gateway reaches it: discovery and keys are read here.
BURST_OIDC_ISSUER_URL=http://127.0.0.1:3000
# The issuer of Burst's tokens: auth.local.issuer.
BURST_OIDC_ISSUER_OVERRIDE=urn:burst
# Burst's tokens carry the user's role in `groups`; the ACL reads it.
BURST_OIDC_GROUPS_CLAIM=groups
# Burst is an internal address, which the plugin SSRF guard blocks otherwise.
BARBACANE_ALLOW_INTERNAL_EGRESS=true
```

The all-in-one image sets these itself when no identity provider is set ([Quick Start](../guide/quick-start.md)).

Burst runs in `trusted-headers` mode behind it, as with an identity provider.
The sign-in, refresh, sign-out and bootstrap operations need no token at the
gateway, and the gateway limits each client address on them.

The gateway checks a token's signature, issuer, audience and expiry. Burst
also checks that its session is live, so a token of a session that signed out
is refused at once.

Barbacane verifies one issuer per route, so behind the gateway a Burst instance
uses either its own accounts or an identity provider, not both.
