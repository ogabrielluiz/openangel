"""What the comparisons share: a copy of the public code in which a few files have one more entry at their end.

An entry reads the cases of a comparison and writes down what the code around it makes of each, one on each line. The code
itself stays as the commit has it.
"""
import os, subprocess, sys
from pathlib import Path


def commit(checkout):
    """The hash and the title of the checkout's commit. It stops if the checkout has changes that no commit has."""
    git = lambda *command: subprocess.run(["git", "-C", checkout, *command], check=True, capture_output=True, text=True).stdout
    if changed := git("status", "--porcelain"):
        sys.exit(f"{checkout} has changes that no commit has:\n{changed}")
    return git("log", "-1", "--format=%H %s")


def copy(checkout, work, entries):
    """Puts the checkout's commit into WORK/copy, with each entry at the end of its file."""
    archive = subprocess.run(["git", "-C", checkout, "archive", "HEAD"], check=True, capture_output=True).stdout
    (work / "copy").mkdir()
    subprocess.run(["tar", "-x", "-C", work / "copy"], check=True, input=archive)
    for path, entry in entries.items():
        with open(work / "copy" / path, "a") as source:
            source.write(entry)


def write_texts(work, texts):
    """All texts go into one file. The byte 0xff, which no text has in UTF-8, stands between two of them."""
    (work / "texts").write_bytes(b"\xff".join(text.encode() for text in texts))


def rust(body):
    """An entry for a file of a Rust crate. In BODY, `texts` has the texts, and `work` is the folder of the comparison."""
    return r"""
#[cfg(test)]
mod compared {
    #[test]
    fn write_what_it_says() {
        let work = std::path::PathBuf::from(std::env::var_os("COMPARED").unwrap());
        let texts = std::fs::read(work.join("texts")).unwrap();
        let texts: Vec<&str> = texts.split(|byte| *byte == 0xff).map(|text| std::str::from_utf8(text).unwrap()).collect();
""" + body + "    }\n}\n"


# Some imports in the TypeScript library name the file that a build would make, such as ./receipt.js. Only receipt.ts exists.
NODE = r"""
import { readFileSync, writeFileSync } from 'node:fs';
import { registerHooks } from 'node:module';
registerHooks({ resolve: (name, context, next) => next(name.startsWith('.') ? name.replace(/\.js$/, '.ts') : name, context) });
const work = process.env.COMPARED, library = work + '/copy/sdks/typescript/src/';
function texts() {
	const bytes = readFileSync(work + '/texts'), texts = [];
	for (let from = 0, to; from <= bytes.length; from = to + 1) {
		to = bytes.indexOf(0xff, from);
		if (to < 0) to = bytes.length;
		texts.push(bytes.toString('utf8', from, to));
	}
	return texts;
}
const write = (name, lines) => writeFileSync(work + '/' + name, lines.map(line => line + '\n').join(''));
"""


def environment(work, **more):
    """For Cargo and Node.js. Cargo's own folder comes first, since another Rust ignores rust-toolchain.toml."""
    path = f"{Path.home()}/.cargo/bin:{os.environ['PATH']}"
    return {"CARGO_TARGET_DIR": str(work / "target"), **os.environ, **more, "PATH": path}


def run(work, script, crates, **more):
    """Runs the script in Node.js and the entries in these crates, each with the target that has its entry."""
    env = environment(work, COMPARED=str(work), **more)
    node = subprocess.Popen(["node", "--input-type=module", "-e", NODE + script], env=env)
    for crate, target in crates.items():
        subprocess.run(["cargo", "test", "-q", "--release", "-p", crate, *target, "write_what_it_says"],
                       cwd=work / "copy", env=env, check=True, stdout=subprocess.DEVNULL)
    if node.wait():
        sys.exit("the script stopped")


def python_library(work):
    """The modules of the Python library, from the copy."""
    sys.path.insert(0, str(work / "copy/sdks/python/src"))
    from openangel import _recipient, _wire
    return _recipient, _wire
