#!/bin/bash
# Installs a package, checks that it works, and uninstalls it. For CI: it adds test scripts to
# ~/scriptify.
# Usage: smoke-test.sh <pkg>

set -euo pipefail

app=/Applications/Scriptify.app
agent=$app/Contents/MacOS/scriptify-agent
work=$(mktemp -d)

wait_for() {
    local what=$1
    shift
    for _ in {1..60}; do
        if "$@" >/dev/null 2>&1; then
            echo "ok: $what"
            return
        fi
        sleep 0.5
    done
    echo "FAILED: $what" >&2
    ls -lR "$work" ~/Library/Logs/Scriptify >&2 || true
    log show --last 3m --style compact --predicate \
        'process IN {"pkd", "Finder", "scriptify-finder", "scriptify-agent", "amfid", "tccd"} AND eventMessage CONTAINS[c] "scriptify" OR process BEGINSWITH "scriptify" AND messageType IN {"error", "fault"}' |
        tail -80 | cut -c1-600 >&2
    exit 1
}

sudo installer -pkg "$1" -target /
codesign --verify --deep --strict "$app"
[[ $(lipo -archs "$agent") == arm64 ]]

# The installer turns the extension on a few seconds after it finishes. Checking any sooner could
# find a process that is about to be stopped.
sleep 10
wait_for "extension is enabled" bash -c "pluginkit -m -i io.github.benstaniford.scriptify.finder | grep -q '^+'"
wait_for "Finder has loaded the extension" pgrep -x scriptify-finder

reply=$("$agent" request '"list"')
echo "ok: agent replies: $reply"

mkdir -p ~/scriptify
printf '%s\n' '#!/bin/bash' '# TITLE: Hidden test' '# SHOW_WINDOW: false' \
    "printf '%s\\n' \"\$@\" > '$work/hidden'" > ~/scriptify/hidden.sh
printf '%s\n' '#!/bin/bash' '# TITLE: Visible test' \
    "test -t 1 && printf '%s\\n' \"\$@\" > '$work/visible'" > ~/scriptify/visible.sh
"$agent" request '"list"' | grep -q 'Hidden test.*Visible test'
echo "ok: new scripts are listed"
mkdir -p ~/scriptify/Group
printf '%s\n' '#!/bin/bash' '# TITLE: Grouped test' '# SHOW_WINDOW: false' \
    "printf '%s\\n' \"\$@\" > '$work/grouped'" > ~/scriptify/Group/grouped.sh
"$agent" request '"list"' | grep -q '"title":"Group","entries":\[{"title":"Grouped test"'
echo "ok: folders are listed"

request() {
    "$agent" request "{\"run\":{\"script\":\"$HOME/scriptify/$1\",\"paths\":[\"$work/it's a [1].txt\"],\"background\":false}}"
}
request hidden.sh
wait_for "hidden script runs" grep -qxF "$work/it's a [1].txt" "$work/hidden"
request Group/grouped.sh
wait_for "script in a folder runs" grep -qxF "$work/it's a [1].txt" "$work/grouped"
request visible.sh
wait_for "visible script runs in Terminal" grep -qxF "$work/it's a [1].txt" "$work/visible"

# An upgrade must leave a working agent and extension.
sudo installer -pkg "$1" -target /
sleep 10
wait_for "agent replies after upgrade" "$agent" request '"list"'
wait_for "extension reloads after upgrade" pgrep -x scriptify-finder

sudo "$app/Contents/Resources/uninstall.sh"
[[ ! -e $app && -e ~/scriptify/hidden.sh ]]
if pluginkit -m -i io.github.benstaniford.scriptify.finder | grep -q .; then
    echo "FAILED: extension is still registered" >&2
    exit 1
fi
echo "ok: uninstalled"
