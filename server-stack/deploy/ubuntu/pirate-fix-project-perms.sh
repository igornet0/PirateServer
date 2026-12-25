#!/usr/bin/env bash
# Fix ownership of a deploy project tree so deploy-server (user pirate) can write logs/state.
# Usage: sudo pirate-fix-project-perms.sh /var/lib/pirate/deploy/projects/p-xxxxxxxx
set -euo pipefail

if [[ "$(id -u)" -ne 0 ]]; then
  echo "pirate-fix-project-perms: must run as root" >&2
  exit 1
fi

PROJECT="${1:-}"
if [[ -z "$PROJECT" ]]; then
  echo "usage: $0 /var/lib/pirate/deploy/projects/<project-id>" >&2
  exit 1
fi

case "$PROJECT" in
  /var/lib/pirate/deploy/projects/*) ;;
  *)
    echo "refusing: project path must be under /var/lib/pirate/deploy/projects/" >&2
    exit 1
    ;;
esac

if [[ ! -d "$PROJECT" ]]; then
  echo "not a directory: $PROJECT" >&2
  exit 1
fi

if ! id pirate &>/dev/null; then
  echo "user pirate not found" >&2
  exit 1
fi

echo "==> chown -R pirate:pirate $PROJECT"
chown -R pirate:pirate "$PROJECT"

echo "==> ensure runtime log directories"
while IFS= read -r -d '' rel; do
  mkdir -p "$PROJECT/$rel"
done < <(
  find "$PROJECT/releases" -maxdepth 3 -type d -name .release -print0 2>/dev/null | while IFS= read -r -d '' stage; do
    printf '%s\0' "${stage#"$PROJECT/"}/.run"
    printf '%s\0' "${stage#"$PROJECT/"}/logs"
    printf '%s\0' "${stage#"$PROJECT/"}/log"
    printf '%s\0' "${stage#"$PROJECT/"}/data/logs"
    dirname="${stage#"$PROJECT/"}"
    printf '%s\0' "$(dirname "$dirname")/logs"
  done
)
mkdir -p "$PROJECT/shared/data/logs" "$PROJECT/shared/logs" "$PROJECT/logs" 2>/dev/null || true
chown -R pirate:pirate "$PROJECT/shared" "$PROJECT/logs" 2>/dev/null || true
chmod -R u+rwX "$PROJECT/shared" 2>/dev/null || true

echo "ok: $PROJECT owned by pirate:pirate"
