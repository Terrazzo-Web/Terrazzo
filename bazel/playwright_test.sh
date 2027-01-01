#!/usr/bin/env bash

set -euo pipefail

USAGE="Usage: $0 <path-to-server-or-launcher> <path-to-target-server-or-> <path-to-terrazzo-server-manifest> <playwright-root> <node-bin> <npx-bin> <test-spec> [<test-spec> ...] -- [playwright-args...]"
SERVER_BIN="${1:?${USAGE}}"
TARGET_SERVER="${2:?${USAGE}}"
TERRAZZO_SERVER_MANIFEST="${3:?${USAGE}}"
PLAYWRIGHT_ROOT="${4:?${USAGE}}"
NODE_BIN="${5:?${USAGE}}"
NPX_BIN="${6:?${USAGE}}"
shift 6

TEST_SPECS=()
while [[ $# -gt 0 && "$1" != "--" ]]; do
  TEST_SPECS+=("${TEST_SRCDIR}/${TEST_WORKSPACE}/$1")
  shift
done
if [[ ${#TEST_SPECS[@]} -eq 0 ]]; then
  echo "${USAGE}" >&2
  exit 1
fi
if [[ $# -gt 0 ]]; then shift; fi

SERVER_BIN="${TEST_SRCDIR}/${TEST_WORKSPACE}/${SERVER_BIN}"
TERRAZZO_SERVER_MANIFEST="${TEST_SRCDIR}/${TEST_WORKSPACE}/${TERRAZZO_SERVER_MANIFEST}"
NODE_BIN="${TEST_SRCDIR}/${TEST_WORKSPACE}/${NODE_BIN}"
NPX_BIN="${TEST_SRCDIR}/${TEST_WORKSPACE}/${NPX_BIN}"
if [[ "${TARGET_SERVER}" == "-" ]]; then
  TERRAZZO_SERVER_BIN="${SERVER_BIN}"
else
  TARGET_SERVER="${TEST_SRCDIR}/${TEST_WORKSPACE}/${TARGET_SERVER}"
  TERRAZZO_SERVER_BIN="${TARGET_SERVER}"
fi
CARGO_MANIFEST_DIR="$(dirname "$(realpath "${TERRAZZO_SERVER_MANIFEST}")")"

TMPDIR_ROOT="${TMPDIR:-/tmp}"
TEST_TMPDIR="${TEST_TMPDIR:-$(mktemp -d "${TMPDIR_ROOT%/}/terrazzo-playwright.XXXXXX")}"
SERVER_LOG="${SERVER_LOG:-${TEST_TMPDIR%/}/server.log}"
SERVER_ENDPOINT_FILE="${SERVER_ENDPOINT_FILE:-${TEST_TMPDIR%/}/server-endpoint}"
TERRAZZO_CONFIG_FILE="${TERRAZZO_CONFIG_FILE:-${TEST_TMPDIR%/}/terrazzo-integration-test/gateway/config.toml}"
SERVER_PID=""
# Bazel retains this directory (including retries) after removing the sandbox.
TEST_OUTPUT_DIR="${TEST_UNDECLARED_OUTPUTS_DIR:-${TEST_TMPDIR%/}/outputs}"
mkdir -p "${TEST_OUTPUT_DIR}"

cleanup() {
  if [[ -n "${SERVER_PID}" ]] && kill -0 "${SERVER_PID}" 2>/dev/null; then
    kill "${SERVER_PID}" 2>/dev/null || true
    wait "${SERVER_PID}" 2>/dev/null || true
  fi
  cp "${SERVER_LOG}" "${TEST_OUTPUT_DIR}/server.log" 2>/dev/null || true
  rm -f "${SERVER_ENDPOINT_FILE}"
}

trap cleanup EXIT

export TEST_TMPDIR

SERVER_ARGS=(
  --port 0
  --set-current-endpoint "${SERVER_ENDPOINT_FILE}"
)
if [[ "${TARGET_SERVER}" != "-" ]]; then
  SERVER_ARGS=(--server-bin "${TARGET_SERVER}" "${SERVER_ARGS[@]}")
fi
CARGO_MANIFEST_DIR="${CARGO_MANIFEST_DIR}" \
RUST_BACKTRACE=1 \
"${SERVER_BIN}" \
    "${SERVER_ARGS[@]}" \
  > "${SERVER_LOG}" 2>&1 &

SERVER_PID="$!"

SERVER_STARTUP_TIMEOUT_SECONDS="${SERVER_STARTUP_TIMEOUT_SECONDS:-30}"
for _ in $(seq 1 "${SERVER_STARTUP_TIMEOUT_SECONDS}"); do
  if [[ -s "${SERVER_ENDPOINT_FILE}" ]]; then
    SERVER_ENDPOINTS="$(<"${SERVER_ENDPOINT_FILE}")"
    SERVER_ENDPOINT="${SERVER_ENDPOINTS%%;*}"
    SERVER_URLS="http://${SERVER_ENDPOINTS//;/;http://}"
    SERVER_URL="${SERVER_URLS%%;*}"
  else
    SERVER_ENDPOINTS=""
    SERVER_URLS=""
    SERVER_URL=""
  fi

  if [[ -n "${SERVER_URL}" ]] && curl --silent --fail --connect-timeout 1 --max-time 2 "${SERVER_URL}" >/dev/null; then
    export HOME="$PLAYWRIGHT_ROOT/home"
    # Each test needs its own temporary directory; the dependency tree is shared.
    export TMPDIR="${TEST_TMPDIR%/}/browser-tmp"
    mkdir -p "${TMPDIR}"
    export PATH="$(dirname "${NODE_BIN}"):${PATH:-}"
    export TERRAZZO_SERVER_BIN
    export CARGO_MANIFEST_DIR
    export TERRAZZO_CONFIG_FILE
    ln -s "${PLAYWRIGHT_ROOT}/node_modules" "node_modules"
    ln -s "${PLAYWRIGHT_ROOT}/package.json" "package.json"
    ln -s "${PLAYWRIGHT_ROOT}/package-lock.json" "package-lock.json"
    TEST_NAMES=()
    for test_spec in "${TEST_SPECS[@]}"; do
      for helper in "$(dirname "${test_spec}")"/*.mjs; do
        cp "${helper}" "$(basename "${helper}")"
      done
      TEST_NAMES+=("$(basename "${test_spec}")")
    done
    BAZEL=1 BASE_URL="${SERVER_URLS}" "${NPX_BIN}" playwright test "${TEST_NAMES[@]}" \
      --workers=1 --trace=retain-on-failure --output="${TEST_OUTPUT_DIR}/playwright" "$@" \
      || (cat "${SERVER_LOG}" >&2 ; exit 1)
    exit 0
  fi
  if ! kill -0 "${SERVER_PID}" 2>/dev/null; then
    echo "Server exited before becoming ready" >&2
    cat "${SERVER_LOG}" >&2
    exit 1
  fi
  sleep 1
done

echo "Timed out waiting for demo server on ${SERVER_URL:-http://127.0.0.1:<unknown-port>/}" >&2
echo "Server log:" >&2
cat "${SERVER_LOG}" >&2
exit 1
