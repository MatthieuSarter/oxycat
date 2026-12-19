#!/usr/bin/env bash

# Only the rules concerned by the files the commit adds or modifies run (lint --precommit).
changed_files="$(mktemp)"
trap 'rm -f "$changed_files"' EXIT
git -c core.quotePath=false diff --cached --name-only --diff-filter=ACMR > "$changed_files"

if [[ -f poetry.lock ]]; then
  poetry install
  poetry run repo-linter lint --precommit "$changed_files"
else
  repo-linter lint --precommit "$changed_files"
fi
