"use strict";
const assert = require("node:assert/strict");
const p = require("plybyte");
const expected = process.argv[2];
if (expected) assert.equal(require("plybyte/package.json").version, expected);
const fs = require("node:fs"), os = require("node:os"), path = require("node:path");
assert.equal(p.nativeVersion(), "1.0.3");
const dir = fs.mkdtempSync(path.join(os.tmpdir(), "plybyte-"));
const db = path.join(dir, "test.pb");
const q = request => p.previewExecuteLossless(db, request);
try {
  q({op:"create",preset:"compact"});
  assert.equal(q({op:"verify"}).count, 0);
  const imported = q({op:"import_pgn",pgn:'[White "Alpha"]\n[Black "Beta"]\n[Result "*"]\n\n1. e4 e5 *\n'});
  assert.equal(imported.committed, 1);
  const record = q({op:"record",id:1n});
  record.game.header.white.id = 18446744073709551615n;
  record.game.header.black.id = 9007199254740993n;
  const replaced = q({op:"replace",expected:imported.snapshot,record});
  const roundtrip = q({op:"record",id:1});
  assert.equal(roundtrip.game.header.white.id, 18446744073709551615n);
  assert.equal(roundtrip.game.header.black.id, 9007199254740993n);
  const key = Array(16).fill(61);
  const changes = [{insert:roundtrip}];
  const receipt = q({op:"commit_idempotent",key,changes,expected:replaced.snapshot});
  assert.deepEqual(q({op:"commit_idempotent",key,changes,expected:replaced.snapshot}), receipt);
  assert.deepEqual(q({op:"mutation_receipt",key,read_only:true}), receipt);
  assert.equal(q({op:"verify"}).count, 2);
  // The original raw JSON transport remains available.
  assert.equal(JSON.parse(p.previewExecute(db,'{"op":"verify"}')).count, 2);
  assert.equal(p.parseLossless('18446744073709551615'), 18446744073709551615n);
  assert.equal(p.stringifyLossless(9007199254740993n), '9007199254740993');
  assert.throws(() => q({op:"record",id:9007199254740992}), RangeError);
  console.log("installed npm native API and lossless entity IDs passed");
} finally {
  fs.rmSync(dir,{recursive:true,force:true});
}
