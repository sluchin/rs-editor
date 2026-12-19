// A line comment
/* A block comment */
/** A doc comment
 * over lines */
'use strict';
import fs from "fs";
export default class Foo extends Bar {
  static async load(path, { a, b }) {
    const text = await fs.readFile(path, 'utf8');
    if (text === null || text === undefined) return false;
    for (const x of [1, 2, 3]) { continue; }
    while (true) { break; }
    try { throw new Error(`bad ${path}`); } catch (e) { console.log(e instanceof Error); } finally {}
    switch (x) { case 1: default: break; }
    return typeof this.value === "number" ? Infinity : NaN;
  }
}
var s = 'it\'s', t = "q\"q", u = `multi
line`;
delete obj.key; void 0; yield x; with (o) {}
let ok = arguments.length in obj;
