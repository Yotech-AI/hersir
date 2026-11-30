// GA-328 QA: Add a device's QR code (lib/qr.ts, written by hand: byte mode, level M, versions 1 to 15) must be one a
// phone's camera reads. With no QR library in the project, a small decoder here reads each code back the way a reader
// does, from the standard's layout (ISO/IEC 18004): the format bits (level M and the mask, BCH-checked, both copies), the
// version bits from version 7 on, the function patterns, the data read in its zigzag with the mask taken off, the blocks
// taken apart, each block's Reed-Solomon check (its syndromes zero, so a reader corrects nothing), and the byte-mode text.
// The versions it picks follow the standard's capacity table for level M.
import { describe, expect, it } from "vitest";
import { qrModules } from "./qr";

// level M by version: error correction codewords per block, blocks, and the most bytes it holds (the standard's table)
const ECC = [0, 10, 16, 26, 18, 24, 16, 18, 22, 22, 26, 30, 22, 22, 24, 24];
const BLOCKS = [0, 1, 1, 1, 2, 2, 4, 4, 4, 5, 5, 5, 8, 9, 9, 10];
const CAPACITY_M = [0, 14, 26, 42, 62, 84, 106, 122, 152, 180, 213, 251, 287, 331, 362, 412];

const EXP: number[] = [], LOG: number[] = [];
for (let i = 0, x = 1; i < 255; i++) { EXP[i] = x; LOG[x] = i; x <<= 1; if (x & 0x100) x ^= 0x11d; }
const mul = (a: number, b: number) => (a && b ? EXP[(LOG[a] + LOG[b]) % 255] : 0);

const rawModules = (v: number) => {
  let n = (16 * v + 128) * v + 64;
  if (v >= 2) { const a = Math.floor(v / 7) + 2; n -= (25 * a - 10) * a - 55; if (v >= 7) n -= 36; }
  return n;
};
const alignments = (v: number) => {
  if (v === 1) return [];
  const n = Math.floor(v / 7) + 2, size = 17 + 4 * v;
  const step = Math.ceil((v * 4 + 4) / (n * 2 - 2)) * 2;
  const out = [6];
  for (let p = size - 7; out.length < n; p -= step) out.splice(1, 0, p);
  return out;
};
const MASKS: ((x: number, y: number) => boolean)[] = [
  (x, y) => (x + y) % 2 === 0, (_x, y) => y % 2 === 0, (x) => x % 3 === 0, (x, y) => (x + y) % 3 === 0,
  (x, y) => (Math.floor(x / 3) + Math.floor(y / 2)) % 2 === 0, (x, y) => ((x * y) % 2) + ((x * y) % 3) === 0,
  (x, y) => (((x * y) % 2) + ((x * y) % 3)) % 2 === 0, (x, y) => (((x + y) % 2) + ((x * y) % 3)) % 2 === 0,
];
const formatBits = (mask: number) => {
  const data = (0 << 3) | mask; // level M is 00
  let rem = data;
  for (let i = 0; i < 10; i++) rem = (rem << 1) ^ ((rem >>> 9) * 0x537);
  return ((data << 10) | rem) ^ 0x5412;
};
const versionBits = (v: number) => {
  let rem = v;
  for (let i = 0; i < 12; i++) rem = (rem << 1) ^ ((rem >>> 11) * 0x1f25);
  return (v << 12) | rem;
};

/** Reads a code as a reader does; throws on anything a reader would refuse. */
function decode(m: boolean[][]): { text: string; version: number; mask: number } {
  const size = m.length;
  expect(m.every((r) => r.length === size)).toBe(true);
  const v = (size - 17) / 4;
  expect(Number.isInteger(v) && v >= 1 && v <= 40).toBe(true);
  const dark = (x: number, y: number) => m[y][x];
  const fn = m.map((r) => r.map(() => false));
  const mark = (x: number, y: number) => { if (x >= 0 && y >= 0 && x < size && y < size) fn[y][x] = true; };

  // the three finder patterns with their separators: a dark ring, a light ring, a dark 3x3 centre
  for (const [cx, cy] of [[3, 3], [size - 4, 3], [3, size - 4]]) {
    for (let dy = -4; dy <= 4; dy++) for (let dx = -4; dx <= 4; dx++) {
      const x = cx + dx, y = cy + dy;
      if (x < 0 || y < 0 || x >= size || y >= size) continue;
      const d = Math.max(Math.abs(dx), Math.abs(dy));
      expect([x, y, dark(x, y)]).toEqual([x, y, d !== 2 && d !== 4]);
      mark(x, y);
    }
  }
  // the timing patterns
  for (let i = 0; i < size; i++) {
    if (!fn[6][i]) { expect(dark(i, 6)).toBe(i % 2 === 0); mark(i, 6); }
    if (!fn[i][6]) { expect(dark(6, i)).toBe(i % 2 === 0); mark(6, i); }
  }
  // the alignment patterns, but where they would cover a finder
  const al = alignments(v);
  al.forEach((ax, i) => al.forEach((ay, j) => {
    if ((i === 0 && j === 0) || (i === 0 && j === al.length - 1) || (i === al.length - 1 && j === 0)) return;
    for (let dy = -2; dy <= 2; dy++) for (let dx = -2; dx <= 2; dx++) {
      expect([ax + dx, ay + dy, dark(ax + dx, ay + dy)]).toEqual([ax + dx, ay + dy, Math.max(Math.abs(dx), Math.abs(dy)) !== 1]);
      mark(ax + dx, ay + dy);
    }
  }));
  // the format bits, both copies, and the dark module
  const first: boolean[] = [], second: boolean[] = [];
  for (let i = 0; i <= 5; i++) { first[i] = dark(8, i); mark(8, i); }
  first[6] = dark(8, 7); first[7] = dark(8, 8); first[8] = dark(7, 8);
  mark(8, 7); mark(8, 8); mark(7, 8);
  for (let i = 9; i < 15; i++) { first[i] = dark(14 - i, 8); mark(14 - i, 8); }
  for (let i = 0; i < 8; i++) { second[i] = dark(size - 1 - i, 8); mark(size - 1 - i, 8); }
  for (let i = 8; i < 15; i++) { second[i] = dark(8, size - 15 + i); mark(8, size - 15 + i); }
  expect(dark(8, size - 8)).toBe(true);
  mark(8, size - 8);
  const read = (b: boolean[]) => b.reduce((a, x, i) => a | (x ? 1 << i : 0), 0);
  expect(read(second)).toBe(read(first));
  const mask = [0, 1, 2, 3, 4, 5, 6, 7].find((k) => formatBits(k) === read(first));
  expect(mask, "format bits of level M with one of the eight masks").toBeDefined();
  // the version bits, both copies, from version 7 on
  if (v >= 7) {
    const bits = versionBits(v);
    for (let i = 0; i < 18; i++) {
      const a = size - 11 + (i % 3), b = Math.floor(i / 3);
      expect(dark(a, b)).toBe(((bits >>> i) & 1) === 1);
      expect(dark(b, a)).toBe(((bits >>> i) & 1) === 1);
      mark(a, b); mark(b, a);
    }
  }
  // the codewords, in the zigzag, the mask taken off
  const total = Math.floor(rawModules(v) / 8);
  const words: number[] = new Array(total).fill(0);
  let i = 0;
  for (let right = size - 1; right >= 1; right -= 2) {
    if (right === 6) right = 5;
    for (let vert = 0; vert < size; vert++) for (let j = 0; j < 2; j++) {
      const x = right - j;
      const y = ((right + 1) & 2) === 0 ? size - 1 - vert : vert;
      if (fn[y][x] || i >= total * 8) continue;
      if (dark(x, y) !== MASKS[mask!](x, y)) words[i >>> 3] |= 1 << (7 - (i & 7));
      i++;
    }
  }
  // the blocks taken apart, each checked: its syndromes are zero
  const nb = BLOCKS[v], ecc = ECC[v];
  const short = nb - (total % nb), shortLen = Math.floor(total / nb);
  const blocks: number[][] = Array.from({ length: nb }, () => []);
  let k = 0;
  for (let p = 0; p <= shortLen; p++) for (let b = 0; b < nb; b++) {
    if (p === shortLen - ecc && b < short) continue; // the short blocks have no byte here
    blocks[b].push(words[k++]);
  }
  expect(k).toBe(total);
  const data: number[] = [];
  for (const blk of blocks) {
    for (let r = 0; r < ecc; r++) {
      const root = EXP[r];
      let s = 0;
      for (const c of blk) s = mul(s, root) ^ c;
      expect(s, `syndrome ${r}`).toBe(0);
    }
    data.push(...blk.slice(0, blk.length - ecc));
  }
  // byte mode, the count, the bytes
  let bit = 0;
  const take = (n: number) => { let x = 0; for (let t = 0; t < n; t++, bit++) x = (x << 1) | ((data[bit >>> 3] >>> (7 - (bit & 7))) & 1); return x; };
  expect(take(4)).toBe(0b0100);
  const count = take(v < 10 ? 8 : 16);
  const bytes = Array.from({ length: count }, () => take(8));
  return { text: new TextDecoder().decode(new Uint8Array(bytes)), version: v, mask: mask! };
}

const LINK = "https://app.hersir.dev/pair#p=0193b0c4-7d1e-7c55-9d2a-1764500000000&h=0193b0c4-1111-7c55-9d2a-55aa66bb77cc&s=k3Jx9QmZ2vB7tYpW5nL0aA";

describe("Add a device's QR code (lib/qr.ts)", () => {
  it("reads back as the pairing link, every check a reader makes passing", () => {
    const m = qrModules(LINK)!;
    const got = decode(m);
    expect(got.text).toBe(LINK);
    expect(got.version).toBe(8); // 135 bytes: version 8 at level M holds 152
  });

  it("reads back for short and long texts, and for UTF-8", () => {
    for (const text of ["HP-7K2Q", "x", "Pair with PC · Hersir", "a".repeat(250), "b".repeat(300), "https://app.hersir.dev/pair#" + "z".repeat(380)]) {
      expect(decode(qrModules(text)!).text).toBe(text);
    }
  });

  it("picks the smallest version that holds the text, by the standard's table for level M, up to version 15", () => {
    for (let v = 1; v <= 15; v++) {
      expect([v, qrModules("q".repeat(CAPACITY_M[v]))?.length]).toEqual([v, 17 + 4 * v]);
      if (v < 15) expect([v, qrModules("q".repeat(CAPACITY_M[v] + 1))?.length]).toEqual([v, 17 + 4 * (v + 1)]);
    }
    expect(qrModules("q".repeat(413))).toBeNull();
  });

  it("chooses its mask and keeps it in the format bits, so codes for different texts use different masks", () => {
    const masks = new Set(["a", "bb", "ccc", LINK, "HP-AAAA", "HP-BBBB", "HP-CCCC", "HP-DDDD", "x".repeat(60), "y".repeat(100)].map((t) => decode(qrModules(t)!).mask));
    expect(masks.size).toBeGreaterThan(1);
  });
});
