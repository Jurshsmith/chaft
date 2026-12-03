#!/usr/bin/env bash
set -euo pipefail

JAVA_BIN=""
if [[ -n "${JAVA_HOME:-}" && -x "${JAVA_HOME}/bin/java" ]]; then
  JAVA_BIN="${JAVA_HOME}/bin/java"
elif [[ -x "$HOME/.local/share/jdk/amazon-corretto-21.jdk/Contents/Home/bin/java" ]]; then
  JAVA_BIN="$HOME/.local/share/jdk/amazon-corretto-21.jdk/Contents/Home/bin/java"
elif [[ -x "/opt/homebrew/opt/openjdk/bin/java" ]]; then
  JAVA_BIN="/opt/homebrew/opt/openjdk/bin/java"
elif [[ -x "/usr/libexec/java_home" ]] && MAC_JAVA_HOME="$(/usr/libexec/java_home -v 17+ 2>/dev/null || /usr/libexec/java_home 2>/dev/null || true)" && [[ -n "${MAC_JAVA_HOME}" && -x "${MAC_JAVA_HOME}/bin/java" ]]; then
  JAVA_BIN="${MAC_JAVA_HOME}/bin/java"
elif command -v java >/dev/null 2>&1 && java -version >/dev/null 2>&1; then
  JAVA_BIN="$(command -v java)"
fi

if [[ -z "${JAVA_BIN}" ]]; then
  echo "error: Java runtime not found; install openjdk or set JAVA_HOME" >&2
  exit 1
fi

TLA_JAR="${TLA2TOOLS_JAR:-$HOME/.local/share/tla/tla2tools.jar}"
if [[ ! -f "${TLA_JAR}" ]]; then
  echo "error: tla2tools.jar not found at ${TLA_JAR}; set TLA2TOOLS_JAR" >&2
  exit 1
fi

exec "${JAVA_BIN}" -XX:+UseParallelGC -cp "${TLA_JAR}" tlc2.TLC "$@"
