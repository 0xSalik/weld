# Security

## Authentication

| Mechanism | Where |
|---|---|
| Password (argon2id) | signup/login; sessions are HttpOnly `SameSite=Lax` cookies |
| Access tokens | Profile → create token (shown once, stored sha256-hashed); use as `Authorization: Bearer <token>` or as the git/API password |
| SSH keys | Profile → SSH keys (SHA256 fingerprints shown); verified by `russh` for git-over-SSH |
| TOTP 2FA | Profile → Set up 2FA (RFC 6238 SHA1/6-digit, otpauth secret); login then requires a code via a short-lived pending token cookie |
| OIDC SSO | Set `WELD_OIDC_*` env vars (see [Configuration](configuration.md)); RS256 id_tokens verified against the issuer JWKS, users auto-provisioned by email |

Disabled accounts cannot sign in, push, or use tokens. The first
registered user is admin.

## Password reset

`POST /~password-reset/request` emails a one-hour link over SMTP when
configured (`WELD_SMTP_*`); links are single-use, stored hashed, and are
only displayed in the UI when `WELD_SHOW_RESET_LINKS=1` (dev).

## Project secrets

Secrets (Settings → Secrets) are AES-256-GCM encrypted with
`WELD_SECRET_KEY` (64 hex chars; a clearly-logged dev fallback is used
when unset — set a real key in production). At build time they substitute
`@secret:name@` in commands, are masked (`***`) in persisted logs, are
never exported as environment variables, and are never sent to agents.

## Branch protection

Settings → Branch protection (`~settings/protection`):

- patterns are globs (`main`, `release/*`, `*`);
- **forbid force-push** is enforced by a generated `pre-receive` hook
  shipped into each bare repo (`weld-protection.conf`);
- **required approvals** gate PR merges (distinct approving reviewers).

## Webhooks & internal hooks

- Outbound webhooks are HMAC-SHA256 signed
  (`X-Weld-Signature: sha256=…`, `X-Weld-Event: …`).
- `/internal/push` (push-trigger hook target) requires the
  `WELD_HOOK_SECRET` shared secret header and is disabled when unset.
- Agent endpoints require per-agent bearer tokens (issued at registration).

## Transport security

Plain HTTP/SSH by default — terminate TLS at your reverse proxy for
production (Weld handles `Host` for OIDC redirect derivation; set
`WELD_OIDC_REDIRECT_URI` explicitly behind a proxy). SSH host key
persists at `<data>/ssh_host_key`; distribute it via your known_hosts
policy rather than accepting on first use blindly.

## Dependency hygiene

CI runs `cargo clippy -D warnings`, tests, a release build, and
`cargo audit` (RustSec) on every push/PR. Vulnerabilities fail the build;
unmaintained-crate advisories are warnings.
