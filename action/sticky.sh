#!/usr/bin/env bash
# One comment per PR, one issue per repo: update in place, never pile up.
#
#   sticky.sh comment PR_NUMBER REPORT_FILE
#   sticky.sh issue CHECK_STATUS REPORT_FILE   (status 0 closes the issue)
#
# Needs `gh` with GH_TOKEN; the repo comes from GITHUB_REPOSITORY.
set -euo pipefail

MARKER='<!-- rosetta-atlas -->'
LABEL='rosetta-drift'
TITLE='Rosetta: the atlas has drifted from the code'
repo="${GITHUB_REPOSITORY:?GITHUB_REPOSITORY is not set}"

case "${1:-}" in
comment)
  pr="$2" report="$3"
  id=$(gh api "repos/$repo/issues/$pr/comments" --paginate \
    --jq "map(select(.body | startswith(\"$MARKER\"))) | .[0].id // empty")
  if [ -n "$id" ]; then
    gh api -X PATCH "repos/$repo/issues/comments/$id" -F body=@"$report" > /dev/null
    echo "updated comment $id"
  else
    gh api -X POST "repos/$repo/issues/$pr/comments" -F body=@"$report" > /dev/null
    echo "commented on #$pr"
  fi
  ;;
issue)
  status="$2" report="$3"
  number=$(gh issue list --repo "$repo" --label "$LABEL" --state open \
    --json number --jq '.[0].number // empty')
  if [ "$status" = 0 ]; then
    if [ -n "$number" ]; then
      gh issue close "$number" --repo "$repo" --comment "The atlas matches the code again." > /dev/null
      echo "closed #$number"
    else
      echo "no drift"
    fi
    exit 0
  fi
  if [ -n "$number" ]; then
    gh issue edit "$number" --repo "$repo" --body-file "$report" > /dev/null
    echo "updated #$number"
  else
    gh label create "$LABEL" --repo "$repo" --color D93F0B \
      --description "The atlas differs from the code" > /dev/null 2>&1 || true
    gh issue create --repo "$repo" --title "$TITLE" --label "$LABEL" --body-file "$report"
  fi
  ;;
*)
  echo "usage: sticky.sh comment PR REPORT | sticky.sh issue STATUS REPORT" >&2
  exit 2
  ;;
esac
