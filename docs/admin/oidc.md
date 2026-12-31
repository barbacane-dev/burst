## OIDC & SSO

Burst authenticates users with tokens from your OpenID Connect identity provider. Which process validates the token depends on the deployment tier ([ADR-014](../../adr/014-gateway-optional-deployment.md)):

- **Standalone** (`auth.mode = "oidc"`, the default): Burst validates the token itself.
- **Gateway** (`auth.mode = "trusted-headers"`): Barbacane's `oidc-auth` plugin validates it and forwards the identity in `X-Auth-*` headers.

Both apply the same rules: the same algorithms, issuer, audience and clock skew checks, the user taken from `sub`, and groups read from the same claim. A deployment can move between the tiers and keep every user.

## How It Works

1. Your identity provider (Keycloak, Auth0, Okta, etc.) issues a JWT after the user logs in.
2. The client sends the JWT as a `Bearer` token in the `Authorization` header, or as `?access_token=` on the three routes a browser opens without headers (the WebSocket, emoji images, attachment downloads).
3. Burst (standalone) or Barbacane (gateway) validates the token's signature against the issuer's published keys, and its expiry, audience and issuer.
4. Burst uses the `sub` claim to look up or create the local user record (JIT provisioning), and syncs the profile and role from the token's claims.

## Standalone Configuration

Set `[auth.oidc]` in `burst.toml`, or the matching variables:

| Variable | Required | Description |
|----------|----------|-------------|
| `BURST_AUTH_OIDC_ISSUER_URL` | Yes | Your identity provider's issuer (e.g., `https://keycloak.example.com/realms/burst`). Burst reads `.well-known/openid-configuration` from it. |
| `BURST_AUTH_OIDC_AUDIENCE` | Recommended | The `aud` value tokens must carry. Unset, a token issued to any of the provider's applications is accepted. |
| `BURST_AUTH_OIDC_GROUPS_CLAIM` | No | The claim holding groups or roles: a name such as `roles`, or a JSON Pointer such as `/realm_access/roles`. |
| `BURST_AUTH_OIDC_ISSUER_OVERRIDE` | No | The `iss` value expected, when Burst reaches the provider at a different URL from the one in its tokens. |

See the [configuration reference](../reference/configuration.md#authoidc) for every setting.

## Gateway Configuration

In the all-in-one image, setting `BURST_OIDC_ISSUER_URL` turns Burst accounts off and needs `OIDC_CLIENT_ID`, the web client's ID at the provider ([Quick Start](../guide/quick-start.md#sign-in-with-an-identity-provider)).

Set `BURST_AUTH_MODE=trusted-headers` and `BURST_AUTH_TRUSTED_PROXIES` on Burst, and the following variables in your Barbacane deployment:

| Variable | Required | Description |
|----------|----------|-------------|
| `BURST_OIDC_ISSUER_URL` | Yes | The OIDC discovery URL of your identity provider (e.g., `https://keycloak.example.com/realms/burst`). |
| `BURST_OIDC_ISSUER_OVERRIDE` | No | Override the issuer value in token validation. Useful when the internal issuer URL differs from the public URL. |
| `BURST_OIDC_GROUPS_CLAIM` | No | The JWT claim that contains user groups/roles. Defaults to `roles`. Set to `groups` for Authelia, or whatever claim your IdP uses. |

The `oidc-auth` plugin in Barbacane is configured in the OpenAPI spec (`specs/burst-api.yaml`) at the global middleware level:

```yaml
x-barbacane-middlewares:
  - name: oidc-auth
    config:
      issuer_url: env://BURST_OIDC_ISSUER_URL
      audience: "burst"
      groups_claim: env://BURST_OIDC_GROUPS_CLAIM
```

## Identity Provider Setup

### Keycloak

1. Create a realm (e.g., `burst`).
2. Create a client with **Client authentication** enabled.
3. Set the **Valid redirect URIs** to your Burst frontend URL.
4. Create roles: `admin`, `moderator`, `member`, `guest`.
5. Assign roles to users. Map realm roles to the `roles` claim in the token using a client scope mapper.
6. Set `BURST_OIDC_ISSUER_URL` to `https://keycloak.example.com/realms/burst`.
7. Set `BURST_OIDC_GROUPS_CLAIM=roles`.

### Auth0

1. Create an application of type **Regular Web Application**.
2. Set the **Allowed Callback URLs** to your Burst frontend URL.
3. Create an API with identifier `burst` (this becomes the `audience`).
4. Use Auth0 Rules or Actions to add a `roles` claim to the access token.
5. Set `BURST_OIDC_ISSUER_URL` to `https://your-tenant.auth0.com/`.
6. Set `BURST_OIDC_GROUPS_CLAIM=roles` (or the custom claim name you chose).

### Okta

1. Create an application of type **Web**.
2. Set the **Sign-in redirect URIs** to your Burst frontend URL.
3. Create an Authorization Server with audience `burst`.
4. Add a `roles` claim to the access token using a custom claims policy.
5. Set `BURST_OIDC_ISSUER_URL` to `https://your-org.okta.com/oauth2/default`.
6. Set `BURST_OIDC_GROUPS_CLAIM=roles`.

### Authelia

1. Configure Burst as an OIDC client in Authelia's `configuration.yml`.
2. Set the **Redirect URIs** to your Burst frontend URL.
3. Add groups in Authelia's user database (e.g., `admin`, `moderator`, `member`).
4. Set `BURST_OIDC_ISSUER_URL` to your Authelia URL (e.g., `https://auth.example.com`).
5. Set `BURST_OIDC_GROUPS_CLAIM=groups`.

## Role Mapping

The groups claim (`BURST_AUTH_OIDC_GROUPS_CLAIM` standalone, `BURST_OIDC_GROUPS_CLAIM` behind the gateway) names the JWT claim that contains user groups. A group listed in `auth.admin_groups` gives the `admin` role, one in `auth.integrator_groups` the `integrator` role, and anything else `member`. By default the lists are `["admin"]` and `["integrator"]`. A token without the claim leaves the stored role as it is, so a role set in the admin panel stands.

To give the roles to groups your provider already has, name them, in `burst.toml`, as `BURST_AUTH_ADMIN_GROUPS` and `BURST_AUTH_INTEGRATOR_GROUPS` (comma-separated), or as `oidc.adminGroups` and `oidc.integratorGroups` in the Helm chart:

```toml
[auth]
admin_groups = ["chat-admins"]
integrator_groups = ["chat-bots"]
```

Burst alone decides the role, in both tiers: the gateway forwards the groups and checks no role ([ADR-020](../../adr/020-roles-decided-by-burst.md)).

The claim name varies by identity provider:

| Provider | Claim | Groups claim setting |
|----------|-------|---------------------------|
| Keycloak | `roles` | `roles` |
| Auth0 | `roles` (or custom) | `roles` |
| Okta | `roles` | `roles` |
| Authelia | `groups` | `groups` |

Your JWT should include the configured claim with group values, for example:

```json
{
  "sub": "a1b2c3d4",
  "groups": ["admin"],
  "preferred_username": "alice"
}
```

If the claim contains multiple values, the highest-privilege role is used.

## Required Groups

By default everyone your identity provider signs in can use Burst. To admit only some of them, list groups in `auth.required_groups` (`BURST_AUTH_REQUIRED_GROUPS`, comma-separated; `oidc.requiredGroups` in the Helm chart): a user must hold at least one of them, by exact name, in the groups claim.

```toml
[auth]
required_groups = ["chat-users", "chat-admins"]
```

It applies in both tiers, to every request an identity from the provider makes, before any user record is created or updated:

- A token holding none of the groups is refused with `403` and the problem type `urn:burst:error:not-in-required-group`; the web client says the account has no access to the instance. Nobody who is refused gets an account.
- A token without the groups claim holds none of them, so it is refused too.
- A user who leaves every required group is refused from their next request; their account and its role stay as they were, and they can use Burst again once they hold a group.
- Burst accounts ([local accounts](local-accounts.md)) and bot API keys are not checked: Burst admits them itself.

With a list set, the groups claim needs to reach Burst: `BURST_AUTH_OIDC_GROUPS_CLAIM` standalone, `BURST_OIDC_GROUPS_CLAIM` behind the gateway.

## JIT User Provisioning

When Burst authenticates a subject it has not seen before, and the subject holds one of the [required groups](#required-groups) if any are set, it creates a user record with the role the groups claim gives, or **member** without one. The username, display name, email and avatar come from the token's claims (`preferred_username`, `name`, `email`, `picture`), and are synced again when they change.

You can then promote the user to a different role from the [admin panel](users.md).

## Local Development

For local development, Burst provides a mock OIDC server on port `9099`. It accepts any credentials for preconfigured users:

- **alice** — has the `admin` role.
- **bob** — has the `member` role.

The mock server issues valid JWTs that Barbacane accepts, so the full authentication flow works locally without an external identity provider.

Start the mock server as part of the standard `docker compose up` development setup.

## Troubleshooting

| Symptom | Likely cause |
|---------|-------------|
| Burst refuses to start: `auth.oidc.issuer_url ... is required in oidc mode` | Standalone: set `BURST_AUTH_OIDC_ISSUER_URL`. Behind the gateway: set `BURST_AUTH_MODE=trusted-headers`. |
| `401 Unauthorized` on all requests | The issuer URL is wrong, or the token's `aud` or `iss` does not match. Run with `RUST_LOG=burst_server=debug` to log why each token is refused. |
| `500` with "cannot verify tokens" in the log | Standalone: Burst cannot reach the identity provider and holds no keys yet. |
| User created with wrong role | The groups claim is missing or `BURST_OIDC_GROUPS_CLAIM` does not match the claim name in your JWT. |
| `403 Forbidden` on admin endpoints | The user is not an admin in Burst: their token holds none of `auth.admin_groups`, or holds groups and none of them gives the role. The user's role is on their profile in the admin panel. |
| `403` with `urn:burst:error:not-in-required-group`, "No access to this instance" in the web client | The user holds none of `auth.required_groups` in the groups claim, or the claim is not configured. The server logs `identity refused: it holds none of the required groups` with the user's `sub`. |
| Issuer mismatch error | The token's `iss` claim does not match the expected issuer. Use `BURST_AUTH_OIDC_ISSUER_OVERRIDE` (standalone) or `BURST_OIDC_ISSUER_OVERRIDE` (gateway) if the internal and external URLs differ. |

## See Also

- [User Management](users.md) for managing roles after provisioning.
- [Barbacane Gateway](../guide/barbacane.md) for gateway configuration details.
