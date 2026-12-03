"""Install exact official release binaries on disposable hosted runners."""
import hashlib
import io
import os
import pathlib
import platform
import urllib.request
import zipfile

system = platform.system()
machine = platform.machine().lower()
if system == "Linux" and machine in ("aarch64", "arm64"):
    asset, expected, libraries = ("libduckdb-linux-arm64.zip", "095194f4a16aa507afcb4c2e83aa682162a87dd8e779c00bc1bd9c0ebb2ec970", ["libduckdb.so"])
elif system == "Darwin":
    asset, expected, libraries = ("libduckdb-osx-universal.zip", "3951dd422902e8a02db6128520b94e71aed88c42af80ead134da0efd62fc49ed", ["libduckdb.dylib"])
elif system == "Windows" and machine in ("amd64", "x86_64"):
    asset, expected, libraries = ("libduckdb-windows-amd64.zip", "4d3e5f2ee009a8fff5b8d43bc50f61c6b246b2b227748bc900f8520ec8fac0b0", ["duckdb.dll","duckdb.lib"])
else:
    raise SystemExit(f"Unsupported pinned platform: {system}/{machine}")
url = "https://github.com/duckdb/duckdb/releases/download/v1.4.2/" + asset
with urllib.request.urlopen(url, timeout=120) as response:
    data = response.read(80 * 1024 * 1024 + 1)
if hashlib.sha256(data).hexdigest() != expected:
    raise SystemExit("DuckDB archive checksum mismatch")
dest = pathlib.Path(os.environ["RUNNER_TEMP"]) / "duckdb-pinned"
dest.mkdir(exist_ok=False)
with zipfile.ZipFile(io.BytesIO(data)) as z:
    for name in libraries + ["duckdb.h"]:
        (dest / name).write_bytes(z.read(name))
with open(os.environ["GITHUB_ENV"], "a", encoding="utf-8") as env:
    env.write(f"DUCKDB_LIB_DIR={dest}\nDUCKDB_INCLUDE_DIR={dest}\n")
    if system == "Linux":
        env.write(f"LD_LIBRARY_PATH={dest}\n")
    elif system == "Darwin":
        env.write(f"DYLD_LIBRARY_PATH={dest}\n")
with open(os.environ["GITHUB_PATH"], "a", encoding="utf-8") as path:
    path.write(str(dest)+"\n")
print(asset, expected)
