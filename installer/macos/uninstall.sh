#!/bin/bash
# Removes Scriptify, but not your scripts. Run with sudo.

[[ $EUID -eq 0 ]] || { echo "Please run with sudo." >&2; exit 1; }

ID=io.github.benstaniford.scriptify
user=$(stat -f %Su /dev/console)
uid=$(id -u "$user")
launchctl asuser "$uid" sudo -u "$user" pluginkit -e ignore -i "$ID.finder"
launchctl asuser "$uid" sudo -u "$user" pluginkit -r /Applications/Scriptify.app/Contents/PlugIns/ScriptifyFinder.appex
launchctl bootout "gui/$uid/$ID.agent" 2>/dev/null
rm -rf "/Library/LaunchAgents/$ID.agent.plist" /Applications/Scriptify.app
pkgutil --forget "$ID"
