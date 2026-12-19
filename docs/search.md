# Search & code intelligence

## Code search

Global pages (project picker + query):

- `/~code-search/text` — regex (or plain text) search over a revision
  via `git grep`; minimum query length 2 to guard against overly broad
  scans; results link to file views with line numbers.
- `/~code-search/files` — file-name search over `git ls-tree -r`.
- `/~code-search/symbols` — definition-shaped matches
  (`fn`/`class`/`def`/`func`/`type`/`interface`/`struct`/`enum`/`impl`/
  `trait` + name), falling back to whole-word occurrences.

Literal-trigram extraction (`literal_trigrams`) is provided for future
indexed search; current matching is exact via `git grep`.

## Project statistics

`~stats` shows file/commit/branch/tag/issue/PR/build counts and a
language bar computed from per-extension line counts at HEAD
(capped traversal).

## Command palette

`⌘K` / `Ctrl-K` opens the palette modal anywhere: type to live-filter
projects, issues, PRs, files (across repos) and commands; `↑`/`↓` +
`Enter` to jump, `Esc` to close. The same search is available as a plain
page at `/~command-palette?q=…` (works without JavaScript).
