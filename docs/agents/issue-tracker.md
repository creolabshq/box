# Issue tracker

Publish issues and specs in [GitHub Issues](https://github.com/creolabshq/box/issues).
In T3 Code, prefer the built-in tools and call `link_issue` for each issue you file or take on.
For operations the tools do not cover, use `gh` after confirming that `gh repo view` targets `creolabshq/box`.

**PRs as a request surface** — no. Exclude external pull requests from triage.

## Wayfinding operations

- Label the map `wayfinder:map`. Create one sub-issue per question with `gh issue create --parent <map>`.
- Give each sub-issue exactly one label from `wayfinder:research`, `wayfinder:prototype`, `wayfinder:grilling` or `wayfinder:task`.
- Add native dependencies with `gh issue edit <issue> --add-blocked-by <blocker>`.
- In map order, pick the first open sub-issue with no assignee and no open blockers. Assign it to yourself before starting.
- Post the answer as a comment, close the issue and add a one-line summary under “Decisions so far” with the issue title as the link.
