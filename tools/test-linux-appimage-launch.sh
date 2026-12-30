#!/usr/bin/env bash
# Dosya Yolu: REPO_ROOT/tools/test-linux-appimage-launch.sh
# Amac: Gercek AppImage paketinin native pencere acilisini dogrular
# Modul - FileType: Test - Bash
# Version: 0.1.0
# Aciklama: Izole X11 oturumunda AppImage extract-and-run ve butunluk kontrolu
# Bagimli Oldugu Katman: CI -> Distribution -> Native UI
set -euo pipefail
[[ $# -eq 2 ]]
package="$(realpath -e -- "$1")"
evidence="$(realpath -m -- "$2")"
mkdir -p -- "$evidence"
[[ -f "$package" && -x "$package" ]]
before="$(sha256sum -- "$package" | cut -d ' ' -f 1)"
profile="$(mktemp -d)"
pid=
cleanup() {
  if [[ -n "$pid" ]]; then
    kill -TERM -- "-$pid" 2>/dev/null || true
    for _ in {1..20}; do
      kill -0 -- "-$pid" 2>/dev/null || break
      sleep 0.1
    done
    kill -KILL -- "-$pid" 2>/dev/null || true
    wait "$pid" 2>/dev/null || true
  fi
  rm -rf -- "$profile"
}
trap cleanup EXIT
export HOME="$profile/home" XDG_DATA_HOME="$profile/data" XDG_CONFIG_HOME="$profile/config"
export XDG_CACHE_HOME="$profile/cache" XDG_STATE_HOME="$profile/state" XDG_RUNTIME_DIR="$profile/runtime"
mkdir -m 700 -p "$HOME" "$XDG_DATA_HOME" "$XDG_CONFIG_HOME" "$XDG_CACHE_HOME" "$XDG_STATE_HOME" "$XDG_RUNTIME_DIR"
export APPIMAGE_EXTRACT_AND_RUN=1
printf 'package_sha256=%s\nrun_id=%s\npr_head_sha=%s\n' "$before" "${GITHUB_RUN_ID:-local}" "${PR_HEAD_SHA:-local}" > "$evidence/result.txt"
printf 'status=STARTED\n' >> "$evidence/result.txt"
setsid "$package" > "$evidence/appimage.log" 2>&1 &
pid=$!
visible=0
for _ in {1..60}; do
  if ! kill -0 "$pid" 2>/dev/null; then
    printf 'status=FAIL_PROCESS_EXIT\n' >> "$evidence/result.txt"
    exit 1
  fi
  if timeout 3 xwininfo -name 'Turkuaz Office' > "$evidence/window.txt" 2>/dev/null &&
      grep -Fq 'Map State: IsViewable' "$evidence/window.txt"; then
    visible=1
    break
  fi
  sleep 1
done
if [[ "$visible" -ne 1 ]]; then
  printf 'status=FAIL_WINDOW_TIMEOUT\n' >> "$evidence/result.txt"
  exit 1
fi
sleep 3
kill -0 "$pid"
timeout 3 xwininfo -name 'Turkuaz Office' > "$evidence/window.txt"
grep -Fq 'Map State: IsViewable' "$evidence/window.txt"
[[ "$(sha256sum -- "$package" | cut -d ' ' -f 1)" == "$before" ]]
printf 'status=PASS\n' >> "$evidence/result.txt"
echo 'OFFICE_LINUX_APPIMAGE_WINDOW_PASS'
