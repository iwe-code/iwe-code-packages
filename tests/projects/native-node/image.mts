import assert from "node:assert/strict";
import { createRequire } from "node:module";
import sharp from "sharp";

const png = await sharp({ create: { width: 2, height: 1, channels: 3, background: "red" } }).png().toBuffer();
const details: sharp.Metadata = await sharp(png).metadata();
assert.equal(details.width, 2);
assert.equal(details.height, 1);
const loadedFiles = Object.keys(createRequire(import.meta.url).cache);
assert.ok(loadedFiles.some((file) => file.endsWith(".node") && file.includes("sharp")));
