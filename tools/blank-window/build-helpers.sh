#!/bin/zsh
# Kompiliert die Swift-Helfer nach target/tools/ (einmalig, braucht Xcode-Command-Line-Tools).
set -e
cd "$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
mkdir -p target/tools
swiftc -O tools/blank-window/winid.swift -o target/tools/winid
swiftc -O tools/blank-window/colors.swift -o target/tools/colors
echo "ok: target/tools/winid, target/tools/colors"
