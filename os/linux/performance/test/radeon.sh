#!/usr/bin/bash
# Tries lyfeos-radeon on a made-up /sys: a card, and a chip inside a processor.
set -euo pipefail
radeon=$(dirname "$0")/../files/usr/libexec/lyfeos-radeon
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
export LYFEOS_SYS=$work RUNTIME_DIRECTORY=$work/run
mkdir -p "$work"/run "$work"/class/hwmon/hwmon{0,1,2}
echo k10temp > "$work/class/hwmon/hwmon0/name"
echo amdgpu | tee "$work"/class/hwmon/hwmon{1,2}/name > /dev/null
card=$work/class/hwmon/hwmon2
is() { [ "$(cat "$card/power1_cap")" = "$1" ] || { echo "The limit is $(cat "$card/power1_cap"), not $1"; exit 1; }; }

[ -z "$("$radeon" show)" ]
! "$radeon" cool 2> /dev/null || exit 1
echo 160000000 | tee "$card"/power1_cap{,_default} > /dev/null
echo 112000000 > "$card/power1_cap_min"
[ "$("$radeon" show)" = "136 160" ]
"$radeon" cool; is 136000000
"$radeon" normal; is 160000000
# Never below what the card allows.
echo 150000000 > "$card/power1_cap_min"
"$radeon" cool; is 150000000
"$radeon" normal; is 160000000
echo 112000000 > "$card/power1_cap_min"
# A limit that was there before comes back, and one set meanwhile stays.
echo 150000000 > "$card/power1_cap"
"$radeon" cool; is 136000000
"$radeon" normal; is 150000000
"$radeon" cool
echo 140000000 > "$card/power1_cap"
"$radeon" normal; is 140000000
# A lower one is left alone.
echo 120000000 > "$card/power1_cap"
export RUNTIME_DIRECTORY=$work
"$radeon" cool; is 120000000
"$radeon" normal; is 120000000
