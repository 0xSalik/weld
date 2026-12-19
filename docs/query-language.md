# Query language

One extensible query engine powers issue/PR/project filtering
(`/projects/<p>/~issues?q=…`, `/~issues?q=…`, saved queries). Errors
include the character position of the problem.

## Grammar

```text
query   := or_expr [ "order by" <field> [asc|desc] ]
or_expr := and_expr ("or" and_expr)*
and_expr:= unary (("and")? unary)*        # juxtaposition = implicit AND
unary   := "not" unary | "(" or_expr ")" | predicate
predicate :=
    <field> ("is" | "is not" | "contains" | "before" | "after") <value>
  | "children" "of" <value>
  | "forks" "of" <value>
  | "mine" | "current"
  | <bareword>                            # contains-match across all fields
field/value := "quoted string" | bareword
```

Operators are case-insensitive; comparisons are case-insensitive for
`is`/`contains`. `before`/`after` are lexicographic (ISO dates and
numbers-as-strings sort correctly).

## Issue fields

`Title`, `State`, `Labels`, `Body`, `Number`, `Author` (username;
powers `mine`).

## Examples

```text
"State" is "Open"
"Labels" contains "bug" and not "State" is "Closed"
("State" is "Open" or "State" is "Committed") and "Labels" contains "ui"
mine
"Title" contains "login" order by "Number" desc
children of "platform"
```

## Saved queries

On the issues page, save the current query text under a name
(per-user, kind `issues`); saved queries are listed below the results.
