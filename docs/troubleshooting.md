# Troubleshooting

## Server won't start

- **`git` not found** — Weld exits at startup with a clear message.
  Install git and ensure it's on `PATH`.
- **Port already in use** — change `WELD_HTTP_PORT`/`WELD_SSH_PORT`
  (SSH port `0` disables SSH).
- **Database locked / migration errors** — only one Weld process should
  open a data dir. Check disk space and that `<data>/weld.db` is writable.

## Git

- **Clone works, push gets 401** — HTTP push needs your password, a
  session cookie, or an access token (as Basic password or Bearer).
  SSH push needs a registered key (Profile → SSH keys) — check with
  `ssh -v git@host` (`Authentications that can continue: publickey,…`).
- **`remote: not found` on clone** — clone URLs are
  `/projects/<path>.git` (HTTP) and `ssh://git@host:6611/<path>.git`.
- **Force-push rejected** — branch protection is on (`~settings/protection`).
- **LFS objects missing after clone** — ensure your git client has
  `git-lfs` installed; the server implements the basic transfer API.

## CI

- **Push triggers don't fire** — `WELD_HOOK_SECRET` must be set (the
  post-receive hook is a no-op without it), and `curl` must exist in the
  server environment for the generated hook. Manual runs always work.
- **Agent builds stuck queued** — executor must be `agent`, the agent
  must be polling the same server URL, and its token must be valid.
- **Kubernetes builds fail to clone** — pods must reach the server:
  set `WELD_CLONE_HOST` (e.g. `host.docker.internal` for kind) and bind
  Weld to `0.0.0.0` (`WELD_BIND`).
- **Secrets show as `***` in logs** — by design (log masking);
  verify substitution with `@secret:name@` in commands on server
  executors (agents never receive secrets).

## Packages

- **401 on upload** — uploads require authentication (Basic/Bearer/session).
- **Cargo publish auth fails** — the registry token format is
  `username:password` in `.cargo/config.toml` (`token = "alice:secret"`).
- **Gem push errors on old rubygems** — rubygems 3.0.x has a client-side
  multipart boundary bug; standard multipart clients (curl) work, and
  `gem install`/`gem list -r` are fully supported.

## SSO / mail

- **SSO button missing** — set both `WELD_OIDC_ISSUER` and
  `WELD_OIDC_CLIENT_ID`.
- **No reset email** — set `WELD_SMTP_*`, or use
  `WELD_SHOW_RESET_LINKS=1` in dev to surface links in the UI.
- **IMAP polls log warnings** — check host/port/credentials;
  `RUST_LOG=weld::imap=debug` for detail. Plain IMAP only (no TLS).

## UI

- **Theme stuck** — the `colorMode` cookie drives Light/Dark/Auto;
  clear cookies or use the segmented control in the top bar.
- **Palette won't open** — `Ctrl/Cmd-K` is captured globally; in some
  terminals/tools the browser shortcut may need its own binding. The
  search pill button always works.
