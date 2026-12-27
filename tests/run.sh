#!/usr/bin/env bash
# Shannon tests itself with stand-ins: no model, microphone or settings of yours are used. Needs a development build
# (cargo build in src-tauri), the interface's server (npm run dev), Python 3, and Betty.
#
#   tests/run.sh                     everything, each part in a window of its own, at once
#   tests/run.sh servers             one part: names (yours and the agents'), servers (starting and stopping), voice, files
#                                    (a sound handed from one agent to another), messages (what an agent hears while it
#                                    works, when its turn runs out, and when its context is full), recovery (a swarm whose models are off,
#                                    then one that crashes, and one that hangs), away (an agent, its computer and its
#                                    model that go away and come back), tools (MCP servers from a registry, added here
#                                    and on another computer), or git (a conversation in a worktree of its own, whose work
#                                    is brought in, with a conflict on the way, and one that works in the folder), or rewind
#                                    (going back to before a request, in a conversation that was closed and opened again),
#                                    or tasks (open tasks that whoever is free takes from the team's shared list, and one
#                                    that is passed on to somebody else),
#                                    or closing (Shannon is closed while an agent is in the middle of a long command)
#   PICTURES=folder tests/run.sh     with pictures of the screens (PALETTE=dusk, or another, for how it looks in that one)
set -euo pipefail
cd "$(dirname "$0")"
here=$PWD
parts=(names servers voice files messages recovery away tools git rewind tasks closing)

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
one=$((port + 1)) two=$((port + 2)) speech=$((port + 3)) far=$((port + 4)) late=$((port + 5))
work=$(mktemp -d "${TMPDIR:-/tmp}/shannon-test.XXXXXX")
cleanup() {
    for p in $one $two $speech $far $late; do python3 "$here/standin.py" $p --stop 2> /dev/null || true; done
    rm -rf "$work"
}
trap cleanup EXIT
export XDG_CONFIG_HOME=$work/config XDG_STATE_HOME=$work/state XDG_DATA_HOME=$work/data
mkdir -p "$XDG_CONFIG_HOME/betty/profiles" "$XDG_CONFIG_HOME/shannon-v2" "$XDG_STATE_HOME" "$XDG_DATA_HOME" "$work/folder"

export SHANNON_TEST=$work
profiles=$XDG_CONFIG_HOME/betty/profiles
profile() {   # file, name, port, the command that starts it
    printf 'name = "%s"\napi = "chat"\nbase_url = "http://127.0.0.1:%s/v1"\ncontext = 65536\nretries = 0\n\n[server]\nhealth = "/health"\nstart_timeout = 20\nstart = "%s"\n' \
        "$2" "$3" "$4" > "$profiles/$1.toml"
}
profile one "Stand-in One" $one "exec python3 '$here/standin.py' $one"
profile two "Stand-in Two" $two "exec python3 '$here/standin.py' $two"
profile broken "Broken" $((port + 9)) "echo out of memory >&2; exit 1"

cat > "$XDG_CONFIG_HOME/shannon-v2/settings.json" << JSON
{"machines": [{"name": "Here", "host": ""}], "notify": false, "sound": false, "look": {"palette": "${PALETTE:-signal}"}}
JSON
cat > "$XDG_CONFIG_HOME/shannon-v2/last-session.json" << JSON
{"host": "", "cwd": "$work/folder", "profile": "one", "mode": "default"}
JSON
cat > "$XDG_CONFIG_HOME/shannon-v2/swarm.json" << JSON
{"stall_minutes": 5, "agents": [
  {"name": "lead", "role": "coordinator", "host": "", "machine": "Here", "profile": "one", "workdir": "$work/lead", "model": ""},
  {"name": "helper", "role": "worker", "host": "", "machine": "Here", "profile": "one", "workdir": "$work/helper", "model": ""}]}
JSON
if [ "$1" = closing ]; then sed -i 's/"stall_minutes": 5/"stall_minutes": 0.5/' "$XDG_CONFIG_HOME/shannon-v2/swarm.json"; fi
if [ "$1" = tasks ]; then
    cat > "$XDG_CONFIG_HOME/shannon-v2/swarm.json" << JSON
{"stall_minutes": 5, "agents": [
  {"name": "lead", "role": "coordinator", "host": "", "machine": "Here", "profile": "one", "workdir": "$work/lead", "model": ""},
  {"name": "helper", "role": "worker", "host": "", "machine": "Here", "profile": "one", "workdir": "$work/helper", "model": ""},
  {"name": "other", "role": "worker", "host": "", "machine": "Here", "profile": "one", "workdir": "$work/other", "model": ""}]}
JSON
fi
if [ "$1" = recovery ] || [ "$1" = away ] || [ "$1" = tools ]; then
    # Another computer (tests/bin/ssh), with a model of its own, and one here that nobody has said how to start.
    mkdir -p "$work/there/.local/bin"
    ln -s "$(command -v "${SHANNON_BETTY:-betty}")" "$work/there/.local/bin/betty"
    printf 'name = "Stand-in Late"\napi = "chat"\nbase_url = "http://127.0.0.1:%s/v1"\ncontext = 65536\nretries = 0\n' $late > "$profiles/late.toml"
    profiles=$work/there/.config/betty/profiles
    mkdir -p "$profiles"
    profile far "Stand-in Far" $far "exec python3 '$here/standin.py' $far"
    cat > "$XDG_CONFIG_HOME/shannon-v2/settings.json" << JSON
{"machines": [{"name": "Here", "host": ""}, {"name": "There", "host": "you@there"}], "notify": false, "sound": false}
JSON
    cat > "$XDG_CONFIG_HOME/shannon-v2/swarm.json" << JSON
{"stall_minutes": 0.5, "agents": [
  {"name": "lead", "role": "coordinator", "host": "", "machine": "Here", "profile": "one", "workdir": "$work/lead", "model": ""},
  {"name": "helper", "role": "worker", "host": "you@there", "machine": "There", "profile": "far", "workdir": "~/helper", "model": ""},
  {"name": "late", "role": "worker", "host": "", "machine": "Here", "profile": "late", "workdir": "$work/late", "model": ""}]}
JSON
fi
if [ "$1" = tools ]; then
    python3 "$here/standin.py" $far & # the registry
    for settings in "$XDG_CONFIG_HOME/betty" "$work/there/.config/betty"; do
        printf '# Mine\n[mcp]\nregistry = "http://127.0.0.1:%s"\n' $far > "$settings/settings.toml"
    done
fi
if [ "$1" = git ] || [ "$1" = rewind ]; then
    # A repository with a program in it, as its owner left it.
    export GIT_CONFIG_GLOBAL=$work/gitconfig GIT_CONFIG_SYSTEM=/dev/null
    git config --global user.name You
    git config --global user.email you@example.com
    git config --global init.defaultBranch main
    mkdir "$work/folder/converter"
    cp convert.py "$work/folder/converter/"
    printf '# Converter\n\n    python3 convert.py 5 km mi\n' > "$work/folder/converter/README.md"
    git -C "$work/folder/converter" init -q
    git -C "$work/folder/converter" add -A
    git -C "$work/folder/converter" commit -qm 'A small unit converter'
    python3 "$here/standin.py" $one & # its model
    if [ "$1" = rewind ]; then
        # The owner writes in a file a moment after the model did.
        (until grep -qs -- --json "$work/folder/converter/README.md"; do sleep 0.2; done; sleep 1.5
         echo 'A line of my own.' >> "$work/folder/converter/README.md") &
    fi
fi
if [ "$1" = away ]; then
    # With the phone link on, agents can send files to a phone.
    echo "{\"enabled\": true, \"bind\": \"127.0.0.1\", \"port\": $((port + 6))}" > "$XDG_CONFIG_HOME/shannon-v2/phone-link.json"
    mkdir -p "$work/there/helper"
    head -c 300000 /dev/urandom > "$work/there/helper/report.bin"
fi
cat > "$XDG_CONFIG_HOME/shannon-v2/selftest.json" << JSON
{"model": "Stand-in One", "folder": "$work/folder", "swarmTask": "", "pictures": "${PICTURES:-}",
 "speech": {"url": "http://127.0.0.1:$speech", "start": "exec python3 '$here/standin.py' $speech", "stop": "", "model": ""},
 "late": "exec python3 '$here/standin.py' $late"}
JSON
python3 "$here/handover.py" make "$work/helper/high"
PATH=$here/bin:$PATH SHANNON_SELFTEST=$1 "${SHANNON:-../src-tauri/target/debug/shannon}"
if [ "$1" = files ]; then python3 "$here/handover.py" same "$work/helper/high" "$work/lead/high"; fi
if [ "$1" = closing ]; then
    ticks=$(wc -l < "$work/helper/ticks")
    sleep 3
    [ "$(wc -l < "$work/helper/ticks")" = "$ticks" ] || { echo "FAIL the agent went on working after Shannon was closed"; exit 1; }
    echo "[selftest] PASS the agent stopped with Shannon, after $ticks seconds of its command"
fi
if [ "$1" = away ]; then
    for who in here there; do
        grep -q "^$who --what=idle" "$work/kept-awake" || { echo "FAIL keeping the computer $who awake"; exit 1; }
    done
    echo "[selftest] PASS both computers were asked to stay awake"
    cmp "$work/there/helper/report.bin" "$XDG_STATE_HOME"/shannon-v2/outbox/*/file || { echo "FAIL the file for the phone"; exit 1; }
    echo "[selftest] PASS the file for the phone is the file that was sent, byte for byte"
fi
if [ "$1" = git ]; then
    cd "$work/folder/converter"
    [ "$(git status --porcelain)$(git worktree list | wc -l)" = 1 ] || { echo "FAIL something was left behind: $(git status --short; git worktree list)"; exit 1; }
    [ "$(python3 convert.py 5 km mi)" = "5 km = 3.1069 mi" ] && [ "$(python3 convert.py 5 km mi --json)" = '{"value": 3.10686, "unit": "mi"}' ] || { echo "FAIL the work of both isn't in the folder"; exit 1; }
    echo "[selftest] PASS the folder has the work of both, and nothing else was left behind"
fi
if [ "$1" = rewind ]; then
    cd "$work/folder/converter"
    cmp convert.py "$here/convert.py" && [ ! -e test_convert.py ] || { echo "FAIL the files aren't as they were"; exit 1; }
    [ "$(tail -n 1 README.md)" = 'A line of my own.' ] || { echo "FAIL the owner's own line is gone"; exit 1; }
    echo "[selftest] PASS the files are as they were, and the owner's own line is still there"
fi
if [ "$1" = tools ]; then
    keys=$work/there/.config/betty/keys.toml
    grep -q 'open sesame' "$keys" && [ "$(stat -c %a "$keys")" = 600 ] || { echo "FAIL the key on the other computer"; exit 1; }
    ! grep -q 'open sesame' "$work/there/.config/betty/settings.toml" || { echo "FAIL the key is in the settings"; exit 1; }
    [ "$(cat "$XDG_CONFIG_HOME/betty/settings.toml")" = "$(printf '# Mine\n[mcp]\nregistry = "http://127.0.0.1:%s"' $far)" ] || { echo "FAIL the settings here aren't as they were"; exit 1; }
    echo "[selftest] PASS the key is in a file of its own there, and the settings here are as they were"
fi
# What Shannon started, it stops: its speech server.
for _ in 1 2 3 4 5 6 7 8 9 10; do
    curl -s -o /dev/null -m 1 "http://127.0.0.1:$speech/health" || exit 0
    sleep 0.3
done
echo "FAIL the speech server outlived Shannon"
exit 1
