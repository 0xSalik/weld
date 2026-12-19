# Git hosting

## Transports

Clone URLs use `/projects/<path>.git`:

```bash
# HTTP(S) — clone/fetch public, push authenticated
git clone http://host:6610/projects/demo.git
git clone http://alice:TOKEN@host:6610/projects/demo.git   # push access

# SSH — register your key in Profile first
git clone ssh://git@host:6611/demo.git
```

- **HTTP** delegates to `git http-backend` (`http.receivepack` enabled).
  Unauthenticated receive-pack returns `401`.
- **SSH** (`russh`) accepts only `git-upload-pack`/`git-receive-pack`
  exec commands, authenticated by registered SSH keys (password auth is
  also accepted). Port via `WELD_SSH_PORT` (default 6611, `0` disables).
- **Git LFS**: basic transfer API at `<repo>/info/lfs/…`
  (batch negotiation, authenticated PUT with sha256 verification,
  public GET). Objects are stored content-addressed under `<data>/lfs/`.

## Browsing

Project pages: Overview, `~files` (tree with last-commit-per-entry
columns, cached by HEAD oid), file view with syntax context, blame
(`~blame/<path>`), history (`~commits`, `~commits/<oid>` with diff),
`~compare?a=<rev>&b=<rev>`, branches/tags with create/delete on the
commits page. Edit files in the browser (`~edit`, commits via a temp
clone) or upload files (`~upload`, multipart).

## Protection

Branch/tag protection rules (`~settings/protection`): glob patterns,
force-push rejection via pre-receive hook, required PR approvals.
Default-branch deletion is refused.

## Forks, wiki, imports

- **Fork**: Overview → Fork (name/description) clones the bare repo into
  a new root-level project.
- **Wiki**: Markdown pages stored as `wiki/<page>.md` in the repository,
  rendered and sanitized (`~wiki`, `~wiki/<page>`), editable in-browser.
- **Import**: `~import` clones any git URL (http/ssh/file) into a new
  project; CLI imports live under [Migration](migration.md).

## Signed commits

Register a GPG public key in Profile. Commit pages then verify the
commit's `gpgsig` with the system `gpg` binary in a throwaway keyring and
show a ✓/✗ signature verdict (requires the author's email to match a
registered user with a key).

## Package-bearing refs

Tags are first-class refs for release workflows (Helm/NuGet/Cargo
publishes often key off them); compare works across any two revisions.
