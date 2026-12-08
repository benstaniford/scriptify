#!/bin/bash
# TITLE: List selected files
# TOOLTIP: Show the size and details of each selected item
# SHOW_WINDOW: true

for item in "$@"; do
    ls -ldh -- "$item"
done
read -rp "Press Enter to close. "
