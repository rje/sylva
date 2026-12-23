// Runs the Khronos glTF validator on the files given. Fails on any error or warning.
// node tools/gltf/validate.mjs target/inputs/gltf-validator/package out/a/a.gltf ...
import { createRequire } from 'node:module';
import fs from 'node:fs';
import path from 'node:path';

const [pkg, ...files] = process.argv.slice(2);
const validator = createRequire(import.meta.url)(path.resolve(pkg));
let bad = 0;
for (const file of files) {
  const dir = path.dirname(file);
  const report = await validator.validateBytes(new Uint8Array(fs.readFileSync(file)), {
    uri: path.basename(file),
    maxIssues: 200,
    externalResourceFunction: (uri) => fs.promises.readFile(path.join(dir, decodeURIComponent(uri))).then((b) => new Uint8Array(b)),
  });
  const { numErrors, numWarnings, numInfos, messages } = report.issues;
  bad += numErrors + numWarnings;
  console.log(`${path.basename(file)}: ${numErrors} errors, ${numWarnings} warnings, ${numInfos} notes, ${report.info.totalTriangleCount} triangles`);
  const seen = {};
  for (const m of messages) (seen[`${m.severity} ${m.code}`] ??= []).push(`${m.pointer ?? ''} ${m.message}`);
  for (const [code, at] of Object.entries(seen)) console.log(`  ${code} x${at.length}: ${at[0]}`);
}
process.exit(files.length && !bad ? 0 : 1);
