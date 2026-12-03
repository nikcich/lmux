#!/usr/bin/env bash
# Builds a throwaway $HOME with a tidy fake project so the demo never shows personal data.
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
H="${LMUX_DEMO_HOME:-/tmp/lmux-demo-home}"
rm -rf "$H"
mkdir -p "$H"
touch "$H/.sudo_as_admin_successful" "$H/.hushlogin"
mkdir -p "$H/projects/acme-api"/{src,tests,scripts,docs} "$H/projects/web-app/src" "$H/notes"

cat > "$H/.bashrc" <<'RC'
export HISTFILE=/dev/null
export LESS='-R'
__git() { local b; b=$(git symbolic-ref --short HEAD 2>/dev/null) && printf ' \001\e[38;5;215m\002(%s)\001\e[0m\002' "$b"; }
PS1='\[\e[38;5;114m\]dev\[\e[0m\] \[\e[38;5;75m\]\w\[\e[0m\]$(__git) \[\e[38;5;245m\]❯\[\e[0m\] '
PROMPT_COMMAND='printf "\e]0;%s\a" "${PWD/#$HOME/\~}"'
export GIT_PAGER=cat PAGER=cat
alias ls='ls --color=auto'
alias ll='ls -lah --color=auto'
alias gl='git log --oneline --graph --decorate --color -14'
export PATH="$HOME/projects/acme-api/scripts:$PATH"
[ "$PWD" = "$HOME" ] && cd ~/projects/acme-api
RC

mkdir -p "$H/.config/lmux"
cat > "$H/.config/lmux/config.toml" <<'CFG'
[window]
check_updates = false
confirm_close = false

[notifications]
desktop = false
sound = false
CFG

cat > "$H/demo-shell" <<'SH'
#!/bin/bash
exec bash --noprofile --rcfile "$HOME/.bashrc" -i
SH
chmod +x "$H/demo-shell"

cd "$H/projects/acme-api"
cat > README.md <<'F'
# acme-api

Tiny demo service used to show off lmux. https://example.com/docs/acme-api
F
cat > src/server.py <<'F'
from routes import register
def main():
    app = register()
    app.run(port=8080)
F
printf 'def register():\n    ...\n' > src/routes.py
printf 'def connect():\n    ...\n' > src/db.py
printf 'def test_health():\n    assert True\n' > tests/test_health.py
printf 'FROM python:3.12-slim\nCOPY . /app\nCMD ["python", "src/server.py"]\n' > Dockerfile
printf '# Architecture\n\nSee https://example.com/docs/architecture for details.\n' > docs/architecture.md

cat > scripts/serve.sh <<'F'
#!/usr/bin/env bash
c() { printf '\e[38;5;%sm%s\e[0m' "$1" "$2"; }
echo "$(c 245 '[boot]') acme-api v0.4.2 starting on $(c 75 http://localhost:8080)"
paths=(/health /api/users /api/users/42 /api/orders /api/orders?limit=20 /static/app.js /api/login)
codes=(200 200 200 201 200 304 401)
i=0
while true; do
  p=${paths[$((i % ${#paths[@]}))]}; code=${codes[$((i % ${#codes[@]}))]}
  col=114; [ "$code" -ge 400 ] && col=203; [ "$code" -eq 304 ] && col=179
  printf '%s %s %-24s %s %sms\n' "$(c 245 "$(date +%H:%M:%S)")" "$(c 111 GET)" "$p" "$(c $col $code)" "$((RANDOM % 40 + 3))"
  i=$((i + 1)); sleep 0.35
done
F
cat > scripts/tests.sh <<'F'
#!/usr/bin/env bash
ok() { printf '  \e[38;5;114m✓\e[0m %s \e[38;5;245m(%sms)\e[0m\n' "$1" "$2"; sleep 0.18; }
bad() { printf '  \e[38;5;203m✗ %s\e[0m\n' "$1"; sleep 0.25; }
echo -e "\e[1mRunning 9 tests\e[0m"
ok "health endpoint returns 200" 12
ok "creates a user" 31
ok "rejects duplicate email" 22
ok "lists orders with pagination" 48
bad "login rate limit -> expected 429, got 200"
ok "serves static assets" 9
ok "handles malformed JSON" 17
ok "closes db connections on shutdown" 64
ok "graceful shutdown" 41
echo
echo -e "\e[38;5;114m8 passed\e[0m, \e[38;5;203m1 failed\e[0m  \e[38;5;245min 0.62s\e[0m"
F
cat > scripts/build.sh <<'F'
#!/usr/bin/env bash
steps=("resolve dependencies" "compile src/server.py" "compile src/routes.py" "compile src/db.py" "bundle assets" "link -> dist/acme-api")
for s in "${steps[@]}"; do
  printf '\e[38;5;75m=>\e[0m %s ' "$s"
  for _ in 1 2 3 4 5 6; do printf '.'; sleep 0.07; done
  printf ' \e[38;5;114mdone\e[0m\n'
done
echo -e "\n\e[1mFinished\e[0m dist/acme-api in 1.4s"
F
cat > scripts/agent.sh <<'F'
#!/usr/bin/env bash
# Stand-in for a coding agent: reports status to lmux the same way the claude/codex wrappers do.
lmux status working --agent Claude
echo -e "\e[38;5;75m●\e[0m Refactoring the auth middleware..."
for f in src/auth.py src/routes.py tests/test_auth.py; do sleep 1.1; echo -e "  \e[38;5;245medit\e[0m $f"; done
sleep 1.2
lmux status waiting --agent Claude
lmux notify --title "Claude Code" "Needs your attention: approve the migration?"
F
chmod +x scripts/*.sh

export GIT_AUTHOR_NAME="Alex Rivera" GIT_AUTHOR_EMAIL="alex@example.com" GIT_COMMITTER_NAME="Alex Rivera" GIT_COMMITTER_EMAIL="alex@example.com"
git init -q -b main
c() { GIT_AUTHOR_DATE="$1" GIT_COMMITTER_DATE="$1" git add -A >/dev/null; GIT_AUTHOR_DATE="$1" GIT_COMMITTER_DATE="$1" git commit -q --allow-empty -m "$2"; }
c "2026-11-03T10:00:00" "Initial commit"
c "2026-11-04T11:20:00" "Add health endpoint"
c "2026-11-06T09:41:00" "Add users routes and tests"
git checkout -q -b feature/auth
echo '# auth' > src/auth.py
c "2026-11-10T15:05:00" "Add login and session tokens"
c "2026-11-11T12:30:00" "Rate-limit login attempts"
git checkout -q main
c "2026-11-12T16:12:00" "Add orders pagination"
echo '# db pool' >> src/db.py
c "2026-11-17T10:48:00" "Pool database connections"
git merge -q --no-ff feature/auth -m "Merge feature/auth" || true
c "2026-11-20T13:22:00" "Add Dockerfile"
c "2026-11-24T17:03:00" "Document architecture"
c "2026-11-26T09:15:00" "Fix 304 handling for static assets"
c "2026-11-28T14:40:00" "Bump to v0.4.2"
git tag v0.4.2

cd "$H/projects/web-app"
printf '# web-app\n' > README.md
printf 'console.log("hello");\n' > src/index.js
git init -q -b main && git add -A && git commit -q -m "Initial commit"
echo "demo home ready: $H"
