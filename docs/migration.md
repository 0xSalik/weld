# Migration from OneDev

Weld can absorb a OneDev (Java) installation in two parts:

## 1. Repositories (`weld import`)

Copy the bare-repository tree from the old server's data directory and
import it (the old server should be stopped):

```bash
weld --data-dir <new-data> import <old-site-projects-dir>
# e.g. import /path/to/onedev/site/projects
```

Each numeric directory containing a bare repo becomes a project named
`imported-<id>` with the repo copied to
`<data>/site/projects/<new-id>.git`. History, branches and tags come
over intact.

## 2. Database contents (`weld import-backup`)

Generate a backup with the old server stopped:

```bash
./bin/backup-db.sh /path/to/backup.zip   # in the OneDev installation
weld --data-dir <new-data> import-backup /path/to/backup.zip <old-site-projects-dir>
```

The backup zip contains per-table XML exports. Weld imports:

- **Users** — names + primary email, disabled flag. Passwords are
  *not* migrated (old hashes are incompatible): imported accounts get
  unusable random passwords and should use
  [password reset](security.md#password-reset). Negative-id system
  users map to the internal `service-desk` user.
- **Projects** — by original path (reused if present), with bare repos
  copied from the site dir when supplied.
- **Issues** — explicit numbers preserved (shared counter bumped),
  state, Type/Priority-style fields become labels.
- **Pull requests** — number, title, description, branches, status
  (OPEN→open, MERGED→merged, CLOSED→discarded), when the backup
  contains them.

Builds, comments, and settings are not imported (documented limit);
recreate CI secrets/webhooks in the UI after migrating.

## 3. Pipelines and URLs

`.onedev-buildspec.yml` files need no changes. Clone URLs change host
(and gain the `/projects/` prefix), but `~` page URLs and REST paths
are preserved — update `WELD_OIDC_*`/webhook endpoints accordingly.

## Importing arbitrary repos

`POST /~import` (UI at `/~import`) clones any git URL —
http/https/ssh/file path — into a new project.
