"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const { generateWiki } = require("./build-wiki.cjs");
const base = "https://github.com/m1nsook/Blackwall";
const docs = {
  "docs/vision.md": "# Vision\n[research](research/README.md#section)\n[license](../LICENSE-MIT)\n[external](https://example.com/)\n" + "\x60\x60\x60text\n[example](missing.md)\n\x60\x60\x60\n",
  "docs/research/README.md": "# Research\n",
  "docs/decisions/README.md": "# Decisions\n[vision](../vision.md)\n",
  "docs/extra/new-page.md": "# Future page\n",
};
test("generates home, sidebar, unique index names and future pages", () => {
  const pages = generateWiki(docs, base, p => p === "LICENSE-MIT" ? "file" : null);
  assert.equal(pages.size, Object.keys(docs).length + 2);
  for (const file of ["Home.md", "_Sidebar.md", "Vision.md", "Research-Index.md", "Architecture-Decisions.md", "Extra-New-Page.md"]) assert.ok(pages.has(file));
  for (const file of ["Home.md", "_Sidebar.md"]) {
    assert.match(pages.get(file), /Language specification|Architecture decisions/);
    assert.match(pages.get(file), /Other documentation/);
    for (const match of pages.get(file).matchAll(/\/wiki\/([A-Za-z0-9-]+)/g)) assert.ok(pages.has(match[1] + ".md"));
  }
  assert.ok(pages.get("Vision.md").includes(base + "/wiki/Research-Index#section"));
  assert.ok(pages.get("Vision.md").includes(base + "/blob/main/LICENSE-MIT"));
  assert.ok(pages.get("Vision.md").includes("[external](https://example.com/)"));
  assert.ok(pages.get("Vision.md").includes("[example](missing.md)"));
});
test("fails rather than overwriting collisions or publishing broken relative links", () => {
  assert.throws(() => generateWiki({"docs/a-b.md":"# A", "docs/a_b.md":"# B"}, base, () => null), /Duplicate wiki page/);
  assert.throws(() => generateWiki({"docs/a.md":"[missing](b.md)"}, base, () => null), /Missing relative link/);
  assert.throws(() => generateWiki({"docs/a.md":"[outside](../../secret)"}, base, () => null), /escapes repository/);
});
