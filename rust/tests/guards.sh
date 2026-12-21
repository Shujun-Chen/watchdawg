#!/bin/bash
# Integration tests for the watchdog safety guards, driven through mock pmset /
# smcDiagnose tools so no root privileges are needed and nothing touches real
# sleep settings. Run: bash rust/tests/guards.sh
set -u
cd "$(dirname "$0")/.."
BIN="${WATCHDOG_BIN:-./target/release/watchdawg}"
[ -x "$BIN" ] || { echo "build first: cargo build --release"; exit 1; }

pass=0; fail=0
ok() { pass=$((pass+1)); echo "  ok  $1"; }
no() { fail=$((fail+1)); echo "  FAIL $1"; }

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

# mock pmset: logs every call; answers -g / -g batt from fixture files
cat > "$tmp/pmset" <<'EOF'
#!/bin/bash
echo "$*" >> "$MOCK_PMSET_LOG"
if [ "$1" = "-g" ] && [ "$2" = "batt" ]; then
  cat "$MOCK_BATT_FILE" 2>/dev/null
elif [ "$1" = "-g" ]; then
  echo " SleepDisabled		${MOCK_DISABLESLEEP:-0}"
elif [ "$1" = "-a" ] && [ "$2" = "disablesleep" ]; then
  exit 0
fi
EOF
chmod +x "$tmp/pmset"

# mock smc: prints fixture file
cat > "$tmp/smc" <<'EOF'
#!/bin/bash
cat "$MOCK_SMC_FILE" 2>/dev/null
exit "${MOCK_SMC_EXIT:-0}"
EOF
chmod +x "$tmp/smc"

run_case() {
  # $1 name, $2 deadline offset secs, $3 batt fixture, $4 smc fixture, $5 smc exit
  local name="$1" off="$2" batt="$3" smc="$4" smc_exit="$5"
  local d="$tmp/$name"; mkdir -p "$d"
  local deadline=$(( $(date +%s) + off ))
  echo "$deadline 20" > "$d/session"
  : > "$d/watchdog.log"
  : > "$d/pmset.log"
  printf '%s\n' "$batt" > "$d/batt"
  printf '%s\n' "$smc" > "$d/smc"
  MOCK_PMSET_LOG="$d/pmset.log" MOCK_BATT_FILE="$d/batt" MOCK_SMC_FILE="$d/smc" MOCK_SMC_EXIT="$smc_exit" \
    WATCHDOG_STATE_DIR="$d" WATCHDOG_PMSET_TOOL="$tmp/pmset" WATCHDOG_SMC_TOOL="$tmp/smc" \
    "$BIN" __watchdog "$d" 1 20 95 2 45 "$tmp/smc" >/dev/null 2>&1 &
  local pid=$!
  echo "$pid" > "$tmp/last_pid"
}

wait_done() {
  local pid="$1" i=0
  while [ "$i" -lt 80 ]; do
    kill -0 "$pid" 2>/dev/null || return 0
    sleep 0.1; i=$((i+1))
  done
  kill -TERM "$pid" 2>/dev/null; sleep 0.3
  return 1
}

AC="Now drawing from 'AC Power'
 -InternalBattery-0 (id=1)	95%; AC attached"
BATT_LOW="Now drawing from 'Battery Power'
 -InternalBattery-0 (id=1)	10%; discharging"
COOL="TCMz , 50.0
TB0T , 30.0
F0Ac , 0"
HOT="TCMz , 99.5
TB0T , 30.0
F0Ac , 0"
BHOT="TCMz , 60.0
TB0T , 47.0
F0Ac , 0"

echo "guard: timeout"
run_case timeout 1 "$AC" "$COOL" 0; pid=$(cat "$tmp/last_pid")
wait_done "$pid" || no "timeout process exited"
grep -q "session timeout, disarming" "$tmp/timeout/watchdog.log" && ok "timeout logged" || no "timeout log"
grep -q "auto-disarmed" "$tmp/timeout/watchdog.log" && ok "auto-disarmed logged" || no "auto-disarmed"
grep -q -- "-a disablesleep 0" "$tmp/timeout/pmset.log" && ok "pmset disablesleep 0 called" || no "pmset reset"
[ ! -f "$tmp/timeout/session" ] && ok "session file removed" || no "session still there"

echo "guard: overheat (SoC streak)"
run_case overheat 30 "$AC" "$HOT" 0; pid=$(cat "$tmp/last_pid")
wait_done "$pid" || no "overheat process exited"
grep -q "overheat: soc 99.5C sustained 2 checks, disarming" "$tmp/overheat/watchdog.log" && ok "SoC overheat disarmed after streak" || no "SoC overheat"
grep -q -- "-a disablesleep 0" "$tmp/overheat/pmset.log" && ok "pmset reset on overheat" || no "pmset reset"

echo "guard: overheat (battery temperature)"
run_case bhot 30 "$AC" "$BHOT" 0; pid=$(cat "$tmp/last_pid")
wait_done "$pid" || no "bhot process exited"
grep -q "overheat: battery 47.0C sustained, disarming" "$tmp/bhot/watchdog.log" && ok "battery overheat disarmed" || no "battery overheat"

echo "guard: low battery on battery power"
run_case lowbatt 30 "$BATT_LOW" "$COOL" 0; pid=$(cat "$tmp/last_pid")
wait_done "$pid" || no "lowbatt process exited"
grep -q "battery 10% below floor 20, disarming" "$tmp/lowbatt/watchdog.log" && ok "low battery disarmed" || no "low battery"
grep -q -- "-a disablesleep 0" "$tmp/lowbatt/pmset.log" && ok "pmset reset on low battery" || no "pmset reset"

echo "guard: battery low but on AC power is ignored"
run_case aclow 2 "$BATT_LOW" "$COOL" 0
sed -i '' "s/Battery Power/AC Power/" "$tmp/aclow/batt"
: > "$tmp/aclow/pmset.log"
# re-run with AC fixture
d="$tmp/aclow"; deadline=$(( $(date +%s) + 2 )); echo "$deadline 20" > "$d/session"; : > "$d/watchdog.log"
MOCK_PMSET_LOG="$d/pmset.log" MOCK_BATT_FILE="$d/batt" MOCK_SMC_FILE="$d/smc" MOCK_SMC_EXIT="0" \
  WATCHDOG_STATE_DIR="$d" WATCHDOG_PMSET_TOOL="$tmp/pmset" WATCHDOG_SMC_TOOL="$tmp/smc" \
  "$BIN" __watchdog "$d" 1 20 95 2 45 "$tmp/smc" >/dev/null 2>&1 &
pid=$!; wait_done "$pid" || no "aclow exited"
grep -q "battery .* below floor" "$d/watchdog.log" && no "battery guard fired on AC" || ok "no battery disarm on AC"
grep -q "session timeout" "$d/watchdog.log" && ok "timed out normally on AC" || no "no timeout on AC"

echo "guard: SMC unreadable is logged, never disarms, then SIGTERM disarms"
run_case smcunread 30 "$AC" "" 1; pid=$(cat "$tmp/last_pid")
sleep 2.4
D="$tmp/smcunread"
grep -q "thermal: SMC unreadable" "$D/watchdog.log" && ok "SMC unreadable logged" || no "SMC unreadable not logged"
grep -q "overheat" "$D/watchdog.log" && no "disarmed without SMC" || ok "no false overheat"
kill -TERM "$pid" 2>/dev/null; wait_done "$pid" || true
grep -q "auto-disarmed" "$D/watchdog.log" && ok "SIGTERM disarms" || no "SIGTERM did not disarm"
[ ! -f "$D/session" ] && ok "session cleaned on SIGTERM" || no "session left on SIGTERM"

echo "guards: $pass passed, $fail failed"
[ "$fail" -eq 0 ]
