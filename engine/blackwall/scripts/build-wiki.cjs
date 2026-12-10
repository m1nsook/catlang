// Generate a navigable flat GitHub Wiki from canonical docs/*.md.
"use strict";
const fs = require("node:fs");
const path = require("node:path");

function resolvePath(source, target) {
  const parts = source.split("/").slice(0, -1);
  for (const part of target.split("/")) {
    if (!part || part === ".") continue;
    if (part === "..") {
      if (!parts.length) throw new Error("Link escapes repository: " + source + " -> " + target);
      parts.pop();
    } else {
      parts.push(part);
    }
  }
  return parts.join("/");
}

const groups = [
  ["Project", ""],
  ["Language specification", "specification"],
  ["Architecture decisions", "decisions"],
  ["Implementation", "implementation"],
  ["Research", "research"],
];

function pageSlug(path) {
  const special = {
    "docs/vision.md": "Vision",
    "docs/roadmap.md": "Roadmap",
    "docs/decisions/README.md": "Architecture-Decisions",
    "docs/research/README.md": "Research-Index",
  };
  if (Object.hasOwn(special, path)) return special[path];
  const stem = path.slice("docs/".length, -3);
  const words = stem.split(/[/_-]+/).filter(Boolean);
  if (words[0] === "decisions") words[0] = "ADR";
  return words.map(word => word[0].toUpperCase() + word.slice(1)).join("-");
}

function generateWiki(docs, base, exists) {
  const slugs = new Map();
  const used = new Set(["home", "_sidebar"]);
  const paths = Object.keys(docs).sort();
  if (!paths.length) throw new Error("No documentation found");
  for (const path of paths) {
    const slug = pageSlug(path);
    if (!/^[A-Za-z0-9-]+$/.test(slug)) throw new Error("Unsupported wiki page name: " + path);
    if (used.has(slug.toLowerCase())) throw new Error("Duplicate wiki page: " + slug);
    used.add(slug.toLowerCase());
    slugs.set(path, slug);
  }
  const wiki = base + "/wiki/";
  const urlFor = path => wiki + slugs.get(path);
  const label = path => {
    const heading = docs[path].match(/^# (.+)$/m);
    return heading ? heading[1].trim() : slugs.get(path).replaceAll("-", " ");
  };
  const link = path => "[" + label(path) + "](" + urlFor(path) + ")";
  const nav = [];
  const grouped = new Set();
  for (const [title, dir] of groups) {
    const items = paths.filter(path => path.slice(5).split("/").slice(0, -1).join("/") === dir ||
      (dir && path.startsWith("docs/" + dir + "/")));
    if (!items.length) continue;
    const sorted = items.sort((a, b) => Number(!a.endsWith("/README.md")) - Number(!b.endsWith("/README.md")) || a.localeCompare(b));
    nav.push("### " + title, "", ...sorted.map(path => "- " + link(path)), "");
    for (const path of sorted) grouped.add(path);
  }
  const other = paths.filter(path => !grouped.has(path));
  if (other.length) nav.push("### Other documentation", "", ...other.map(path => "- " + link(path)), "");
  const result = new Map();
  result.set("Home.md", [
    "# Blackwall documentation", "",
    "Blackwall is an independent, general-purpose programming language and toolchain.",
    "Start with the [repository quick start](" + base + "/blob/main/README.md#quick-start) or explore the language and engineering documentation below.", "",
    "The [active development plan](" + base + "/blob/main/PLANS.md) tracks verified progress and remaining work. The wiki mirrors the repository's documentation on main; edit source documents in the repository rather than editing generated pages here.", "",
    ...nav,
  ].join("\n") + "\n");
  result.set("_Sidebar.md", [
    "## Blackwall", "",
    "- [Home](" + wiki + "Home)",
    "- [Quick start](" + base + "/blob/main/README.md#quick-start)",
    "- [Active development plan](" + base + "/blob/main/PLANS.md)", "",
    ...nav,
  ].join("\n") + "\n");

  for (const path of paths) {
    let fence = null;
    const body = docs[path].split("\n").map(line => {
      const match = line.match(/^ {0,3}(\x60{3,}|~{3,})(.*)$/);
      if (match) {
        if (!fence) fence = match[1];
        else if (match[1][0] === fence[0] && match[1].length >= fence.length && !match[2].trim()) fence = null;
        return line;
      }
      if (fence) return line;
      return line.replace(/(?<!!)\[([^\]\n]+)\]\(([^)\s]+)\)/g, (original, name, href) => {
        if (/^(?:[a-z][a-z0-9+.-]*:|\/\/|#|\/)/i.test(href)) return original;
        const hash = href.indexOf("#");
        const raw = hash < 0 ? href : href.slice(0, hash);
        const fragment = hash < 0 ? "" : href.slice(hash);
        const target = resolvePath(path, decodeURIComponent(raw));
        if (slugs.has(target)) return "[" + name + "](" + urlFor(target) + fragment + ")";
        const kind = exists(target);
        if (!kind) throw new Error("Missing relative link: " + path + " -> " + href);
        const url = base + (kind === "directory" ? "/tree/main/" : "/blob/main/") +
          target.split("/").map(encodeURIComponent).join("/");
        return "[" + name + "](" + url + fragment + ")";
      });
    }).join("\n");
    result.set(slugs.get(path) + ".md", body.trimEnd() + "\n\n---\n\n[Edit source in the repository](" +
      base + "/blob/main/" + path.split("/").map(encodeURIComponent).join("/") + ")\n");
  }
  return result;
}

function main() {
  const output = process.argv[2];
  if (!output) throw new Error("Usage: node scripts/build-wiki.cjs OUTPUT_DIRECTORY");
  const root = path.resolve(__dirname, "..");
  const docs = {};
  function walk(dir) {
    for (const entry of fs.readdirSync(path.join(root, dir), { withFileTypes: true })) {
      const relative = dir + "/" + entry.name;
      if (entry.isDirectory()) walk(relative);
      else if (entry.isFile() && entry.name.endsWith(".md")) docs[relative] = fs.readFileSync(path.join(root, relative), "utf8");
    }
  }
  walk("docs");
  const base = (process.env.GITHUB_SERVER_URL || "https://github.com") + "/" + (process.env.GITHUB_REPOSITORY || "m1nsook/Blackwall");
  const pages = generateWiki(docs, base, relative => {
    const info = fs.statSync(path.join(root, relative), { throwIfNoEntry: false });
    return info?.isDirectory() ? "directory" : info?.isFile() ? "file" : null;
  });
  // Only create a new output directory; never delete an existing directory.
  fs.mkdirSync(output);
  for (const [name, body] of pages) fs.writeFileSync(path.join(output, name), body, "utf8");
  console.log("Generated " + pages.size + " wiki files");
}

module.exports = { generateWiki };
if (require.main === module) main();
