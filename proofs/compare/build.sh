#!/bin/bash
# Compiles the tool `answer` with the programs that it calls, for x86-64 Linux.
#
# usage: build.sh COMPILER LIBRARY BUILT
#
# LIBRARY is the folder of stage 2, which has Rattle's own library as compiled from the same commit. The result is BUILT/answer.
set -euo pipefail

compiler=$(realpath "$1") library=$(realpath "$2")
mkdir -p "$3"
out=$(realpath "$3")
cd "$(dirname "$(realpath "$0")")/.."
export LC_ALL=C
rm -f "$out/answer"

# step STEP CRATE ARGUMENT..
step() {
  "$compiler" "$1" --library-crates core,os,access,heap,global,alloc,std --crate-name "$2" --output "$out/$2.$1" "${@:3}"
}

# compile CRATE ROOT DEPENDENCY..
compile() {
  local options=() one
  for one in "${@:3}"; do options+=(--interface "$one.interface" --codegen-interface "$one.codegen-interface"); done
  echo "$1"
  step interface "$1" "${options[@]}" "$2"
  step codegen-interface "$1" "${options[@]}" "$2"
  step object "$1" --baseline "${options[@]}" "$2"
}

# Each program stands after those that it uses.
below=("$library/core") objects=("$out/answer.object")
for crate in line time holding connecting reading keeping changing; do
  compile "$crate" "$crate/src/lib.rt" "${below[@]}"
  below+=("$out/$crate") objects+=("$out/$crate.object")
done
compile answer compare/src/main.rt "$library/std" "${below[@]}"
for crate in core os access global alloc heap std; do objects+=("$library/$crate.object"); done
step link answer --unproved "${objects[@]}"
mv "$out/answer.link" "$out/answer"
chmod +x "$out/answer"
