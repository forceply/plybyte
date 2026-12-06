"use strict";

// Preserve integer lexemes rather than converting an already-rounded Number.
const MIN_I64 = -(1n << 63n);
const MAX_U64 = (1n << 64n) - 1n;

function parseLossless(text) {
  return JSON.parse(text, (_key, value, context) => {
    if (typeof value !== "number" || Number.isSafeInteger(value)) return value;
    if (typeof context?.source !== "string") {
      throw new Error("PlyByte lossless JSON requires a supported Node runtime");
    }
    if (/^-?(0|[1-9][0-9]*)$/.test(context.source)) return BigInt(context.source);
    return value;
  });
}

function stringifyLossless(value) {
  return JSON.stringify(value, (_key, item) => {
    if (typeof item === "bigint") {
      if (item < MIN_I64 || item > MAX_U64) throw new RangeError("PlyByte integer outside native 64-bit range");
      if (typeof JSON.rawJSON !== "function") throw new Error("PlyByte lossless JSON requires a supported Node runtime");
      return JSON.rawJSON(item.toString());
    }
    if (typeof item === "number" &&
        (!Number.isFinite(item) || (Number.isInteger(item) && !Number.isSafeInteger(item)))) {
      throw new RangeError("Use BigInt for integers outside the JavaScript safe range");
    }
    return item;
  });
}

module.exports = {parseLossless, stringifyLossless};
