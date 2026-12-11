// After the build: a Brotli and a gzip copy beside every text file of dist, made once at the
// highest setting. The server sends the copy a browser accepts (ServeDir, precompressed) and
// never compresses per request. Node's own zlib: no dependency.
import { readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { brotliCompressSync, constants, gzipSync } from "node:zlib";

const TEXT = /\.(js|css|html|svg|json|txt|map|webmanifest)$/;
let plain = 0;
let brotli = 0;
function walk(dir) {
  for (const name of readdirSync(dir)) {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) walk(path);
    else if (TEXT.test(name)) {
      const bytes = readFileSync(path);
      // A copy that is not smaller is not worth a file.
      const br = brotliCompressSync(bytes, {
        params: { [constants.BROTLI_PARAM_QUALITY]: 11 },
      });
      const gz = gzipSync(bytes, { level: 9 });
      if (br.length < bytes.length) writeFileSync(`${path}.br`, br);
      if (gz.length < bytes.length) writeFileSync(`${path}.gz`, gz);
      plain += bytes.length;
      brotli += Math.min(br.length, bytes.length);
    }
  }
}
walk(new URL("../dist", import.meta.url).pathname);
console.log(
  `compressed copies: ${(plain / 1024).toFixed(0)} kB of text is ${(brotli / 1024).toFixed(0)} kB as Brotli`,
);
