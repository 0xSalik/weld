# Pull requests

Routes: `/~pulls` (global), `/projects/<p>/~pulls`,
`/projects/<p>/~pulls/<number>`.

## Lifecycle

Create from a source branch to a target branch (same project; forks are
root-level projects, so cross-fork PRs use branch names within the
project model). Title/description (Markdown), merge strategy, then:

- **Comment** and **Review** (approve / request changes / comment).
- **Discard** / **Reopen**.
- **Merge** — executed for real in a temp clone, honouring branch
  protection approval gates (see [Security](security.md#branch-protection)).

## Merge strategies

| Strategy | Behaviour |
|---|---|
| `CREATE_MERGE_COMMIT_IF_NECESSARY` | Fast-forward when possible, else merge commit |
| `CREATE_MERGE_COMMIT` | Always `--no-ff` merge commit |
| `SQUASH_SOURCE_BRANCH_COMMITS` | Squash into one commit on target |
| `REBASE_SOURCE_BRANCH_COMMITS` | Rebase source onto target, fast-forward push |

The detail page shows commits ahead (`target..source`), the activity
timeline (comments/reviews), reactions, and a watch toggle.
Watchers and the author are notified on comments/reviews/merges;
`pull.opened`/`pull.merged` webhooks fire (see [API](api.md#webhooks)).

## Code comments

Per-file/line comments (`~code-comments`) are anchored to a commit and
the exact line text; when the file moves on, positions are remapped by
finding the snapshot line in the current version (nearest match), shown
as “remapped 2 → 3”. Resolve/unresolve from the list. Comments trigger
no notifications yet (watch the project for push notifications).
