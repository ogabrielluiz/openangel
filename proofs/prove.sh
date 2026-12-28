#!/bin/bash
# Proves one of the programs here with the compiler alone, without Bazel. The steps are those of tests/prover/advice.sh and
# tests/programs/variants.sh in Rattle.
#
# usage: prove.sh PROGRAM COMPILER CLONE OUT [--trial | --verdict]
#
# PROGRAM is the folder of a crate, which has the folder's name. It may use the crates in the folders beside it. CLONE is the
# root of a clone of Rattle, at the commit that COMPILER was built from. OUT is a folder for this script alone. It keeps what
# is slow to make, and is emptied for another COMPILER, another commit or another version of this script.
#
# It proves the program against the contracts of core and of the crates beside it. With --trial it only reports the goals
# that are open. With --verdict it also proves core and those crates, and makes OUT/PROGRAM.verdict, the proved executable.
set -euo pipefail

program=$(realpath "$1") compiler=$(realpath "$2") clone=$(realpath "$3") wanted=${5:-}
mkdir -p "$4"
out=$(realpath "$4") beside=$(dirname "$program") crate=$(basename "$program")
export LC_ALL=C

stop() {
  echo "error: $*" >&2
  exit 1
}
case $wanted in "" | --trial | --verdict) ;; *) stop "there is no option $wanted" ;; esac
[ "$wanted" != --verdict ] || [ -e "$program/src/main.rt" ] || stop "$crate is a library, and only a program can have a verdict"
case $program$out in *[[:space:]]*) stop "no folder may have white space in its name: $program, $out" ;; esac

# A step trusts the cache that it finds beside its output, and an old one has let false claims pass (docs/THREAT_MODEL.md,
# "Known holes"). So each step starts without what an earlier run left of it, and OUT starts over with another compiler, commit
# or version of this script.
made_by=$(sha256sum < "$compiler")
made_by+=" $(sha256sum < "$0")"
made_by+=" $(git -C "$clone" rev-parse HEAD)"
if [ "$(cat "$out/made-by" 2> /dev/null)" != "$made_by" ]; then
  if [ -e "$out/made-by" ]; then
    # The mark names nothing until OUT is empty. mv puts a new file there, since mistakes.py gives a link to the mark of its OUT.
    echo "being emptied" > "$out/made-by.new"
    mv "$out/made-by.new" "$out/made-by"
    find "$out" -mindepth 1 ! -path "$out/made-by" -delete
  elif [ -n "$(ls -A "$out")" ]; then
    stop "$out has files that this script didn't make, so give another OUT"
  fi
  echo "$made_by" > "$out/made-by"
fi
rm -rf "$out/$crate".*          # if this proof fails, no earlier one is left

# once NAME COMMAND.. runs it, unless it has passed before.
once() {
  [ -e "$out/$1.passed" ] && return
  echo "$1"
  "${@:2}"
  touch "$out/$1.passed"
}

# Its own copy, since the call table is written into the clone, and a bootstrap may be at work there.
copy_clone() {
  rm -rf "$out/clone"
  git clone --quiet "$clone" "$out/clone"
}

# The folder and the name of each library of logic, in the order of bazel/BUILD.bazel. Only a verdict needs the last one.
libraries() {
  local lists='/name = "(compiler_logic|stated_logic|logic|linux_logic)"/,/^\)/'
  sed -En "$lists"' s|.*"//([^"]*)": "([^"]*)".*|\1 \2|p' bazel/BUILD.bazel |
    sed 's|^antt:std |antt/lib |; s|^antt:native |antt/lib/native |; s|^antt:reals |antt/lib/reals |' |
    sed 's|^antt:text |antt/lib/native-text |; s|^antt:|antt/port/|; s|^logic/linux/table |build/call-table |'
}

# A line for each library, as compiler/proving/known-logic expects. bootstrap/steps.sh does the same for the first two lists.
hash_libraries() {
  (source bootstrap/steps.sh && rm -rf build/call-table && write_call_table build/call-table/src)
  local folder library
  libraries | while read -r folder library; do
    bash bazel/hash_library.sh "$library" "$folder/src" $(find -L "$folder/src" -name '*.antt' -printf '%P\n' | sort)
  done > "$out/logic.hashes"
}

# step STEP CRATE ARGUMENT..
step() {
  rm -rf "$out/$2.$1" "$out/$2.$1".*
  "$compiler" "$1" --crate-name "$2" --library-crates core --threads "${THREADS:-4}" --output "$out/$2.$1" "${@:3}"
}

proving_step() {
  step "$@" "${logic[@]}" --checked-logic "$out/core.logic"
}

# antt_files OPTION FOLDER [PREFIX]
antt_files() {
  [ ! -d "$2" ] || find -L "$2" -name '*.antt' -printf "$1 ${3:-}%P=%p\n" | sort
}

# outputs OPTION KIND CRATE..
outputs() {
  local name
  for name in "${@:3}"; do echo "$1 $out/$name.$2"; done
}

# The crates that this one uses, from the folders beside it, and those that they use. Each stands after the ones it uses.
uses() {
  local name
  for name in $(sed -nE 's/^use ([a-z_]+)::.*/\1/p' "$beside/$1"/src/*.rt | sort -u); do
    [ ! -d "$beside/$name/src" ] || { uses "$name"; echo "$name"; }
  done | awk '!seen[$0]++'
}

# The front end's two steps, and the options for the steps after them.
compile() {
  root=$(ls "$beside/$1"/src/{lib,main}.rt 2> /dev/null || :) below="core $(uses "$1")"
  source="$(outputs --interface interface $below) $(outputs --codegen-interface codegen-interface $below) $root"
  step interface "$1" $source
  step codegen-interface "$1" $source
  source+=" $(outputs --contracts contracts $below)"
}

# library CRATE makes what a crate above it needs, and with --verdict its proof too.
library() {
  compile "$1"
  proving_step contracts "$1" $source $(antt_files --antt "$beside/$1/specs") $(antt_files --antt "$beside/$1/lemmas" Lemmas/)
}

library_theorem() {
  proving_step theorem "$1" $source --contracts "$out/$1.contracts" $(antt_files --antt "$beside/$1/proofs")
  proving_step typing "$1" $(outputs --contracts contracts $below) "$out/$1.theorem"
}

once clone copy_clone
cd "$out/clone/rattle"
once hashes hash_libraries
logic=(--untracked --logic-hashes "$out/logic.hashes")
while read -r folder library; do logic+=(--logic "$library=$PWD/$folder/src"); done < <(libraries)

core=library/core core_source="$PWD/library/core/src/lib.rt"
once logic step logic core "${logic[@]}"
once core-interface step interface core $core_source
once core-codegen-interface step codegen-interface core $core_source
once core-contracts proving_step contracts core $core_source $(antt_files --antt "$PWD/$core/specs") \
  $(antt_files --antt "$PWD/$core/proofs" | sed -n 's|^--antt Impls|--antt ../proofs/Impls|p')
if [ "$wanted" = --verdict ]; then
  unproved=$(tr -d ' \n' < $core/BUILD.bazel | sed -n 's/.*,unproved=\[\([^]]*\)\].*/\1/p' |
    sed 's/"\([^"]*\)",\?/--unproved-module \1 /g')
  once core-theorem proving_step theorem core $unproved $core_source --contracts "$out/core.contracts" \
    $(antt_files --antt "$PWD/$core/proofs")
  once core-typing proving_step typing core "$out/core.theorem"
fi

for name in $(uses "$crate"); do
  echo "$name"
  library "$name"
  [ "$wanted" != --verdict ] || library_theorem "$name"
done
echo "$crate"
if [ "$wanted" != --trial ] && [ -e "$program/src/lib.rt" ]; then
  library "$crate"
  library_theorem "$crate"
else
  compile "$crate"
  proving_step theorem "$crate" ${wanted/--verdict/} $source $(antt_files --spec "$program/specs") \
    $(antt_files --spec "$program/lemmas" Lemmas/) $(antt_files --antt "$program/proofs")
fi
case $wanted in
  "") echo "$crate is proved, if what it uses keeps its promises:" $below ;;
  --verdict)
    proving_step verdict "$crate" $(outputs "" typing core $(uses "$crate")) "$out/$crate.theorem"
    # A program that runs out of stack at once would get a verdict too, so this one has to run.
    chmod +x "$out/$crate.verdict"
    "$out/$crate.verdict"
    echo "the compiler gives $crate its verdict, and the proved executable ends with 0: $out/$crate.verdict"
    ;;
esac
