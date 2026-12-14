#!/usr/bin/env bash
# Test the public declarations without any of the workspace's dev dependencies.
set -euo pipefail
cd "$(dirname "$0")/../packages/bevy-react"
consumer=$(mktemp -d)
trap 'rm -rf -- "$consumer"' EXIT
npm pack --pack-destination "$consumer" --silent
awk '/^```tsx$/ { in_code=1; next } /^```$/ { in_code=0 } in_code' README.md > "$consumer/main.tsx"
test -s "$consumer/main.tsx"
cd "$consumer"
echo '{"private":true}' > package.json
npm install --ignore-scripts --no-audit --no-fund ./bevy-react-*.tgz \
  react@19.1.0 @types/react@19.1.8 typescript@5.9.3
./node_modules/.bin/tsc --noEmit --strict --module esnext --target es2020 \
  --moduleResolution bundler --jsx react-jsx main.tsx
