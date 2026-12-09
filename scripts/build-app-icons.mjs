import { mkdir, readFile, writeFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import path from "node:path";
import { Resvg } from "@resvg/resvg-js";
import png2icons from "png2icons";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const output = path.join(root, "dist");
const svg = await readFile(path.join(root, "companion/assets/app-icon.svg"));
const png = Buffer.from(new Resvg(svg, { fitTo: { mode: "width", value: 1024 } }).render().asPng());

await mkdir(output, { recursive: true });
await writeFile(path.join(output, "AppIcon.png"), png);

const icns = png2icons.createICNS(png, png2icons.BICUBIC, 0);
const ico = png2icons.createICO(png, png2icons.BICUBIC, 0, false, true);
if (!icns || !ico) throw new Error("Could not create macOS and Windows app icons.");

await writeFile(path.join(output, "AppIcon.icns"), icns);
await writeFile(path.join(output, "AppIcon.ico"), ico);
console.log("Generated dist/AppIcon.png, dist/AppIcon.icns, and dist/AppIcon.ico from companion/assets/app-icon.svg");
