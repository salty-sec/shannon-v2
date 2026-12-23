#!/usr/bin/env bash
# Shannon tests itself with stand-ins: no model, microphone or settings of yours are used. Needs a development build
# (cargo build in src-tauri), the interface's server (npm run dev), Python 3, and Betty.
#
#   tests/run.sh                     everything, each part in a window of its own, at once
#   tests/run.sh servers             one part: names (yours and the agents'), servers (starting and stopping), voice, or
#                                    files (a sound handed from one agent to another)
#   PICTURES=folder tests/run.sh     with pictures of the screens
set -euo pipefail
cd "$(dirname "$0")"
here=$PWD
parts=(names servers voice files)

if [ $# = 0 ]; then
    pids=()
    for part in "${parts[@]}"; do "$here/run.sh" "$part" 2>&1 | sed "s/^/$part  /" & pids+=($!); done
    failed=0
    for pid in "${pids[@]}"; do wait "$pid" || failed=1; done
    exit $failed
fi

# Each part has its own ports, settings and folders.
port=18400
for part in "${parts[@]}"; do port=$((port + 10)); [ "$part" = "$1" ] && break; done
one=$((port + 1)) two=$((port + 2)) speech=$((port + 3))
work=$(mktemp -d "${TMPDIR:-/tmp}/shannon-test.XXXXXX")
cleanup() {
    for p in $one $two $speech; do python3 "$here/standin.py" $p --stop 2> /dev/null || true; done
    rm -rf "$work"
}
trap cleanup EXIT
export XDG_CONFIG_HOME=$work/config XDG_STATE_HOME=$work/state XDG_DATA_HOME=$work/data
mkdir -p "$XDG_CONFIG_HOME/betty/profiles" "$XDG_CONFIG_HOME/shannon-v2" "$XDG_STATE_HOME" "$XDG_DATA_HOME" "$work/folder"

profile() {   # file, name, port, the command that starts it
    printf 'name = "%s"\napi = "chat"\nbase_url = "http://127.0.0.1:%s/v1"\ncontext = 65536\nretries = 0\n\n[server]\nhealth = "/health"\nstart_timeout = 20\nstart = "%s"\n' \
        "$2" "$3" "$4" > "$XDG_CONFIG_HOME/betty/profiles/$1.toml"
}
profile one "Stand-in One" $one "exec python3 '$here/standin.py' $one"
profile two "Stand-in Two" $two "exec python3 '$here/standin.py' $two"
profile broken "Broken" $((port + 9)) "echo out of memory >&2; exit 1"

cat > "$XDG_CONFIG_HOME/shannon-v2/settings.json" << JSON
{"machines": [{"name": "Here", "host": ""}], "notify": false, "sound": false}
JSON
cat > "$XDG_CONFIG_HOME/shannon-v2/last-session.json" << JSON
{"host": "", "cwd": "$work/folder", "profile": "one", "mode": "default"}
JSON
cat > "$XDG_CONFIG_HOME/shannon-v2/swarm.json" << JSON
{"stall_minutes": 5, "agents": [
  {"name": "lead", "role": "coordinator", "host": "", "machine": "Here", "profile": "one", "workdir": "$work/lead", "model": ""},
  {"name": "helper", "role": "worker", "host": "", "machine": "Here", "profile": "one", "workdir": "$work/helper", "model": ""}]}
JSON
cat > "$XDG_CONFIG_HOME/shannon-v2/selftest.json" << JSON
{"model": "Stand-in One", "folder": "$work/folder", "swarmTask": "", "pictures": "${PICTURES:-}",
 "speech": {"url": "http://127.0.0.1:$speech", "start": "exec python3 '$here/standin.py' $speech", "stop": "", "model": ""}}
JSON
python3 "$here/handover.py" make "$work/helper/high"
PATH=$here/bin:$PATH SHANNON_SELFTEST=$1 "${SHANNON:-../src-tauri/target/debug/shannon}"
if [ "$1" = files ]; then python3 "$here/handover.py" same "$work/helper/high" "$work/lead/high"; fi
# What Shannon started, it stops: its speech server.
for _ in 1 2 3 4 5 6 7 8 9 10; do
    curl -s -o /dev/null -m 1 "http://127.0.0.1:$speech/health" || exit 0
    sleep 0.3
done
echo "FAIL the speech server outlived Shannon"
exit 1
