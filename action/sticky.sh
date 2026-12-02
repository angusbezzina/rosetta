#!/usr/bin/env bash
# One comment per PR, one issue per repo: update in place, never pile up.
#
#   sticky.sh comment PR_NUMBER REPORT_FILE
#   sticky.sh issue CHECK_STATUS REPORT_FILE   (status 0 closes the issue)
#   sticky.sh images PR_NUMBER SHA DIR REPORT_FILE
#       push DIR/before.png and DIR/after.png to the `rosetta-images` branch
#       and add them to the report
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
images)
  pr="$2" sha="$3" dir="$4" report="$5"
  branch=rosetta-images
  if ! gh api "repos/$repo/git/ref/heads/$branch" --jq .object.sha > /dev/null 2>&1; then
    # An orphan branch holding only images, created through the API.
    blob=$(gh api -X POST "repos/$repo/git/blobs" -f encoding=utf-8 \
      -f content="Map images for pull requests, written by the Rosetta action." --jq .sha)
    tree=$(gh api -X POST "repos/$repo/git/trees" -f "tree[][path]=README.md" \
      -f "tree[][mode]=100644" -f "tree[][type]=blob" -f "tree[][sha]=$blob" --jq .sha)
    commit=$(gh api -X POST "repos/$repo/git/commits" -f message="Rosetta map images" \
      -f tree="$tree" --jq .sha)
    gh api -X POST "repos/$repo/git/refs" -f ref="refs/heads/$branch" -f sha="$commit" > /dev/null
  fi
  tmp=$(mktemp)
  urls=()
  for name in before after; do
    path="pr-$pr/${sha:0:12}/$name.png"
    printf '{"message":"Map images for #%s","branch":"%s","content":"%s"}' \
      "$pr" "$branch" "$(base64 < "$dir/$name.png" | tr -d '\n')" > "$tmp"
    gh api -X PUT "repos/$repo/contents/$path" --input "$tmp" > /dev/null
    urls+=("https://github.com/$repo/blob/$branch/$path?raw=true")
  done
  rm -f "$tmp"
  {
    echo
    echo "<details open><summary>Map before and after</summary>"
    echo
    echo "| Before | After |"
    echo "|---|---|"
    echo "| ![before](${urls[0]}) | ![after](${urls[1]}) |"
    echo
    echo "</details>"
  } >> "$report"
  echo "added map images"
  ;;
*)
  echo "usage: sticky.sh comment PR REPORT | sticky.sh issue STATUS REPORT | sticky.sh images PR SHA DIR REPORT" >&2
  exit 2
  ;;
esac
