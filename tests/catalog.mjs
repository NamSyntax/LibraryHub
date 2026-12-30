import assert from "node:assert/strict";
import { test } from "node:test";
import { h, index, match, plus, suggestions } from "../web/catalog.js";

test("Unicode lookup and markup are treated as text", () => {
  assert.ok(match("Đỗ Minh Dũng", "dung do"));
  assert.ok(match("Año", "an\u0303o"));
  assert.ok(!match("Harbor", "harbor dock"));
  assert.equal(h('<img ">&'), "&lt;img &quot;&gt;&amp;");
});
test("Due dates use calendar days through a leap day and year end", () => {
  assert.equal(plus("2024-02-27", 2), "2024-02-29");
  assert.equal(plus("2026-12-30", 14), "2027-01-13");
});
test("Same card and copy codes do not collapse identities or count returned copies", () => {
  const { totals, open, active, readers, books } = index({
    readers: [{ name: "Ed", card: "S1" }],
    copies: [{ title: "Dune", code: "S1" }],
    loans: [
      { id: 1, code: "S1", card: "S1", closed: "2026-12-01" },
      { id: 3, code: "B1", card: "S1", due: "2026-12-18" },
      { id: 2, code: "S1", card: "S1", due: "2026-12-18" },
    ],
  });
  assert.equal(totals.get("S1"), 2);
  assert.equal(open[0].id, 2);
  assert.equal(active.get("S1").id, 2);
  assert.equal(readers.get("S1").name, "Ed");
  assert.equal(books.get("S1").title, "Dune");
});

test("Available copies stay visible beyond the first eight title matches", () => {
  const catalog = Array.from({ length: 15 }, (_, i) => ({ title: "A Tale", code: String(i) }));
  const found = suggestions(catalog, "tale", (b) => b.code !== "13");
  assert.equal(found.length, 8);
  assert.equal(found[0].code, "13");
});
