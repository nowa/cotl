// Makes `nums.jsonl`: numbers of 64 bits with what ECMAScript writes for each.
//
// cotl writes a num as ECMAScript lays a number out (Number::toString), and with a
// point where the number is whole. This file is that comparison: the test
// `a_num_is_laid_out_as_another_language_lays_it_out` of `src/ops.rs` reads it. A
// number is given by its bits, so that nothing is rounded on the way.
//
//     node cotl/core/tests/nums.js > cotl/core/tests/nums.jsonl

"use strict";

// The same numbers at every run: a generator of its own, with a fixed start.
let state = 20261130n;
function next() {
  state ^= (state << 13n) & 0xffffffffffffffffn;
  state ^= state >> 7n;
  state ^= (state << 17n) & 0xffffffffffffffffn;
  return state;
}

const view = new DataView(new ArrayBuffer(8));
function bits(number) {
  view.setFloat64(0, number);
  return view.getBigUint64(0).toString(16).padStart(16, "0");
}
function ofBits(all) {
  view.setBigUint64(0, all);
  return view.getFloat64(0);
}

const numbers = [];
// Every power of ten that a number of 64 bits holds, and its neighbours.
for (let power = -323; power <= 308; power += 1) {
  const exact = Number(`1e${power}`);
  numbers.push(exact, -exact, exact * 1.5, exact * 9.999999);
}
// Where the layout changes, and the numbers beside those places.
for (const edge of [1e-7, 1e-6, 1e-5, 1e15, 1e16, 1e20, 1e21, 1e22]) {
  const at = BigInt(`0x${bits(edge)}`);
  for (let step = -3n; step <= 3n; step += 1n) {
    numbers.push(ofBits(at + step));
  }
}
// Numbers as a person writes them.
for (let count = 0; count < 600; count += 1) {
  const digits = Number(next() % 1000000n);
  const places = Number(next() % 12n);
  numbers.push(digits / 10 ** places, digits * 10 ** places);
}
// Numbers that lie just between two shortest ways of writing them: whole numbers of
// sixteen digits with eighths after them. There the one with an even last digit is
// written.
for (let count = 0; count < 600; count += 1) {
  const whole = 2 ** 49 + Number(next() % BigInt(2 ** 53 - 2 ** 49));
  numbers.push(whole + Number(next() % 8n) / 8);
}
// Any bits at all.
for (let count = 0; count < 1200; count += 1) {
  numbers.push(ofBits(next()));
}

for (const number of numbers) {
  if (Number.isFinite(number) && number !== 0) {
    console.log(JSON.stringify({ bits: bits(number), text: String(number) }));
  }
}
