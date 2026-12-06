"use strict";
const assert = require("node:assert/strict");
const {parseLossless, stringifyLossless} = require("./node-integers.cjs");
const json = '{"id":18446744073709551615,"safe":9007199254740991,"firstUnsafe":9007199254740992,"signed":-9223372036854775808,"text":"9007199254740993","fraction":1.25}';
const value = parseLossless(json);
assert.deepEqual(value, {
  id: 18446744073709551615n, safe: 9007199254740991, firstUnsafe: 9007199254740992n,
  signed: -9223372036854775808n, text: "9007199254740993", fraction: 1.25
});
assert.equal(stringifyLossless(value), json);
assert.throws(() => stringifyLossless({id: Number.MAX_SAFE_INTEGER + 1}), RangeError);
assert.throws(() => stringifyLossless({id: 1n << 64n}), RangeError);
assert.throws(() => stringifyLossless({id: Infinity}), RangeError);
assert.deepEqual(parseLossless(stringifyLossless({nested:[1,9007199254740993n]})), {nested:[1,9007199254740993n]});
console.log("lossless integer lexemes and range checks passed");
