# Issues, boards, iterations & time tracking

Routes: `/~issues` (global), `/projects/<p>/~issues`,
`/projects/<p>/~issues/<number>`, `/projects/<p>/~boards`,
`/projects/<p>/~iterations`.

## Issues

Create with title, Markdown body, and comma-separated labels
(e.g. `bug, priority:high` — labels are free text; `Type=`/`Priority=`
from imported data are preserved as label text). Issue detail supports:

- comments (Markdown, watches notified),
- state/labels/assignee/iteration updates,
- reactions (👍 ❤️ 🎉 👀, toggle),
- watch/unwatch,
- time logging (minutes + note; total shown on the issue).

Issue and PR numbers share one per-project counter.

## Boards

Kanban columns follow the default state list
(**Open → Committed → Test Ready → Released → Closed**). Move cards with
the per-card state form. Columns show live counts.

## Iterations

Create named iterations under `~iterations`; assign issues from the
detail page. The list shows per-iteration issue counts.

## Service desk

Two ingestion paths, both creating issues authored by the system user
`service-desk` with label `service-desk`:

1. **IMAP polling** — set `WELD_IMAP_*` (see
   [Configuration](configuration.md)). Mail to
   `servicedesk+<project-path>@domain` routes by the plus-address;
   otherwise `WELD_SERVICEDESK_PROJECT` is the fallback. Messages are
   parsed (headers, multipart text parts, quoted-printable/base64
   bodies) and marked `\Seen` after ingestion.
2. **HTTP endpoint** — `POST /projects/<p>/~service-desk` with
   `from_email`, `title`, `body` (used by tests and simple integrations).

## Notifications

Watching a project notifies you about new issues/PRs and failed builds;
watching an issue/PR covers its comments and reviews. Inbox:
`/~notifications` (bell in the top bar).
