// Writes the .DS_Store with which Finder opens the disk image: node scripts/disk-window.mjs <volume>
import { execFileSync } from "node:child_process";
import { statSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import * as layout from "./disk-layout.mjs";

const volume = "islnd";
const background = ".background.tiff";

const numbers = (bytes, ...values) => {
  const buffer = Buffer.alloc(bytes * values.length);
  values.forEach((value, index) => buffer.writeUIntBE(value, index * bytes, bytes));
  return buffer;
};
const short = (...values) => numbers(2, ...values);
const long = (...values) => numbers(4, ...values);
const utf16 = (text) => Buffer.from(text, "utf16le").swap16();
const pascal = (text, size) => {
  const buffer = Buffer.alloc(size);
  buffer.write(text, 1);
  buffer[0] = Buffer.byteLength(text);
  return buffer;
};
const sinceMacEpoch = (date) => Math.floor(date / 1000) + 2_082_844_800;

/** An alias record, as Finder keeps the picture. It names the volume as its users see it, never where it was built. */
export function alias({ file, folderId, fileId, volumeCreated, fileCreated }) {
  const [volumeDate, fileDate] = [sinceMacEpoch(volumeCreated), sinceMacEpoch(fileCreated)];
  const name = utf16(file);
  const volumeName = utf16(volume);
  const tag = (kind, data) => Buffer.concat([short(kind, data.length), data, Buffer.alloc(data.length % 2)]);
  const body = Buffer.concat([
    short(0),
    pascal(volume, 28),
    long(volumeDate),
    Buffer.from("H+"),
    short(0),
    long(folderId),
    pascal(file, 64),
    long(fileId, fileDate),
    Buffer.alloc(8),
    short(0xffff, 0xffff),
    Buffer.alloc(16),
    tag(0, Buffer.from(volume)),
    tag(16, Buffer.concat([short(0), long(volumeDate), short(0)])),
    tag(17, Buffer.concat([short(0), long(fileDate), short(0)])),
    tag(2, Buffer.from(`${volume}:${file}`)),
    tag(14, Buffer.concat([short(name.length / 2), name])),
    tag(15, Buffer.concat([short(volumeName.length / 2), volumeName])),
    tag(18, Buffer.from(`/${file}`)),
    tag(19, Buffer.from(`/Volumes/${volume}`)),
    short(0xffff, 0),
  ]);
  return Buffer.concat([Buffer.alloc(4), short(body.length + 8, 2), body]);
}

const whole = ["backgroundType", "viewOptionsVersion"];
const plist = (values) => {
  const xml = Object.entries(values).map(([key, value]) => {
    const kind = Buffer.isBuffer(value)
      ? `<data>${value.toString("base64")}</data>`
      : typeof value === "boolean"
        ? `<${value}/>`
        : typeof value === "number"
          ? whole.includes(key) ? `<integer>${value}</integer>` : `<real>${value}</real>`
          : `<string>${value}</string>`;
    return `<key>${key}</key>${kind}`;
  });
  return execFileSync("plutil", ["-convert", "binary1", "-o", "-", "-"], { input: `<plist version="1.0"><dict>${xml.join("")}</dict></plist>` });
};

/** A .DS_Store with all records in one leaf: a file of blocks, each a power of two long and placed at a multiple of that. */
export function store(records) {
  const page = 4096;
  const leaf = Buffer.concat([
    long(0, records.length),
    ...records.map(([file, code, type, data]) => Buffer.concat([long(file.length), utf16(file), Buffer.from(code + type), data])),
  ]);
  if (leaf.length > page) throw new Error("The records don't fit into one page.");

  const [tree, root, leafAt] = [32, 2048, 4096];
  const free = Array.from({ length: 32 }, (_, width) => (width > 5 && width < 31 && width !== 11 && width !== 12 ? long(1, 2 ** width) : long(0)));
  const allocator = Buffer.concat([
    long(3, 0, root | 11, tree | 5, leafAt | 12),
    Buffer.alloc(253 * 4),
    long(1),
    Buffer.from("\x04DSDB"),
    long(1),
    ...free,
  ]);

  // Every place in the file is counted from behind its first four bytes.
  const bytes = Buffer.alloc(4 + leafAt + page);
  Buffer.concat([long(1), Buffer.from("Bud1"), long(root, 2048, root)]).copy(bytes);
  long(2, 0, records.length, 1, page).copy(bytes, 4 + tree);
  allocator.copy(bytes, 4 + root);
  leaf.copy(bytes, 4 + leafAt);
  return bytes;
}

const blob = (data) => Buffer.concat([long(data.length), data]);
const place = ([x, y]) => blob(Buffer.concat([long(x, y), Buffer.from("ffffffffffff0000", "hex")]));

export function diskWindow(picture) {
  const { width, height } = layout.picture;
  // Someone who has Finder show hidden files finds these below the picture.
  const below = height + 160;
  return store([
    [".", "bwsp", "blob", blob(plist({
      ContainerShowSidebar: false,
      ShowPathbar: false,
      ShowSidebar: false,
      ShowStatusBar: false,
      ShowTabView: false,
      ShowToolbar: false,
      WindowBounds: `{{200, 200}, {${width}, ${height}}}`,
    }))],
    [".", "icvp", "blob", blob(plist({
      arrangeBy: "none",
      backgroundColorBlue: 1,
      backgroundColorGreen: 1,
      backgroundColorRed: 1,
      backgroundImageAlias: picture,
      backgroundType: 2,
      gridOffsetX: 0,
      gridOffsetY: 0,
      gridSpacing: 100,
      iconSize: layout.icon,
      labelOnBottom: true,
      showIconPreview: true,
      showItemInfo: false,
      textSize: layout.text,
      viewOptionsVersion: 1,
    }))],
    [".", "vSrn", "long", long(1)],
    [background, "Iloc", "blob", place([layout.app[0], below])],
    [".VolumeIcon.icns", "Iloc", "blob", place([layout.applications[0], below])],
    ["Applications", "Iloc", "blob", place(layout.applications)],
    ["islnd.app", "Iloc", "blob", place(layout.app)],
  ]);
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const root = process.argv[2];
  const [folder, file] = [root, join(root, background)].map((path) => statSync(path));
  const picture = alias({ file: background, folderId: folder.ino, fileId: file.ino, volumeCreated: folder.birthtimeMs, fileCreated: file.birthtimeMs });
  writeFileSync(join(root, ".DS_Store"), diskWindow(picture));
}
