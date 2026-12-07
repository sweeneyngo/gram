"""Apply each deliberate bug, run the invariant tests, and exit non-zero if any mutant survives or its pattern is missing."""
import pathlib
import subprocess
import sys

MUTANTS = [
    ("edit bound overestimates", "src/rules.rs",
     "a.letter(i) != b.letter(i)).count() as u32;", "a.letter(i) != b.letter(i)).count() as u32 + 1;"),
    ("swap bound not halved", "src/rules.rs",
     "edit_distance(a, b, self.sub, self.indel).div_ceil(2)", "edit_distance(a, b, self.sub, self.indel)"),
    ("bidir joins meeting word twice", "src/search.rs",
     "back.pop();", ""),
    ("bidir checks meeting before marking", "src/search.rs",
     "if self.known(1 - side, w).is_some() {", "if self.known(1 - side, w).is_some() && self.known(side, w).is_none() {"),
    ("landmark bound inflated", "src/search.rs",
     "Some(u32::from(x.abs_diff(y)))", "Some(u32::from(x.abs_diff(y)) + 1)"),
    ("delete shifts wrong", "src/word.rs",
     "Code(low | (high << (BITS * i)))", "Code(low | (high << (BITS * (i + 1))))"),
    ("buckets skip first letter", "src/graph.rs",
     "(0..w.len()).for_each(|i| table", "(1..w.len()).for_each(|i| table"),
    ("swap skips position 0", "src/rules.rs",
     ".filter(|&i| w.letter(i) != w.letter(i + 1))", ".filter(|&i| i > 0 && w.letter(i) != w.letter(i + 1))"),
    ("A* pops shallowest first", "src/search.rs",
     "let Some(v) = buckets[f].pop() else {", "let Some(v) = (!buckets[f].is_empty()).then(|| buckets[f].remove(0)) else {"),
]

survivors = 0
for name, file, old, new in MUTANTS:
    path = pathlib.Path(file)
    original = path.read_text()
    if original.count(old) != 1:
        print(f"SETUP FAIL: {name}: pattern found {original.count(old)} times")
        survivors += 1
        continue
    path.write_text(original.replace(old, new))
    try:
        ok = subprocess.run(["cargo", "test", "--release", "-q", "--test", "invariants"],
                            capture_output=True).returncode == 0
    finally:
        path.write_text(original)
    print(("SURVIVED: " if ok else "caught:   ") + name)
    survivors += ok
sys.exit(1 if survivors else 0)
