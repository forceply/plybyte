"""Native engine correctness on real hosted OS targets, not cross-compilation."""
import os, pathlib, platform, subprocess, tempfile, shutil
here=pathlib.Path(__file__).resolve().parent
binroot=here/"target"/"release"
root=pathlib.Path("results-platform")
root.mkdir(exist_ok=False)
ext=".exe" if os.name=="nt" else ""
(root/"environment.txt").write_text(platform.platform()+"\n"+subprocess.check_output(["rustc","+1.97.1","-vV"],text=True))
for engine in ["sqlite-full","sqlite-optimized","sqlite-native","redb","lmdb","duckdb"]:
    for case in ["lifecycle","recovery","native_snapshot","index_check","index_recovery","annotated_check","delta_check","concurrent"] + ([] if os.name=="nt" else ["publication"]):
        with tempfile.TemporaryDirectory(prefix="plybyte-platform-",dir=os.environ.get("RUNNER_TEMP")) as d:
            # Every process owns the only database under this scratch directory.
            with (root/f"{engine}-{case}.txt").open("w") as out:
                subprocess.run([str(binroot/(case+ext)),engine,str(pathlib.Path(d)/"db")],stdout=out,stderr=subprocess.STDOUT,check=True,timeout=120)
if os.name=="nt":
    (root/"limitations.txt").write_text("Unix directory-fsync publication intentionally not qualified on Windows.\n")
(root/"scope.txt").write_text("DuckDB 1.4.2 pinned dynamic library included; Windows publication intentionally excluded.\n")
