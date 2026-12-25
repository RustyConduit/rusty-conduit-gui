import { describe, test } from "node:test";
import assert from "node:assert/strict";

import { THEMES, parseTheme } from "./theme.ts";

describe("parseTheme", () => {
  test("keeps every offered theme and follows the system for anything else", () => {
    for (const { value } of THEMES) assert.equal(parseTheme(value), value);
    for (const raw of [null, "", "Dark", "blue"]) assert.equal(parseTheme(raw), "auto");
  });
});
