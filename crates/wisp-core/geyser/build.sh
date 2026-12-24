#!/bin/bash
# Builds wisp-skins.jar, the Geyser extension Wisp puts beside the servers it hosts (see
# `phones::skins_for_phones`). The jar is kept in the repository, so building Wisp needs no Java:
# run this only after changing the source. Takes a Geyser jar (the Spigot one) to build against.
#   ./build.sh ~/Downloads/Geyser-Spigot.jar
set -euo pipefail
geyser=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
cd "$(dirname "$0")"
out=$(mktemp -d)
trap 'rm -r "$out"' EXIT
javac --release 21 -proc:none -g:none -cp "$geyser" -d "$out" src/app/wisp/skins/*.java
cp extension.yml "$out"
# The same bytes each time.
find "$out" -exec touch -t 202601010000 {} +
rm -f wisp-skins.jar
(cd "$out" && zip -qX9 "$OLDPWD/wisp-skins.jar" extension.yml app/wisp/skins/*.class)
unzip -l wisp-skins.jar
