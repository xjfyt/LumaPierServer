import { expect, it } from "vitest";
import { changePageSelection } from "./pageSelection";

it("keeps unique selections across pages and filters and clears only the current page", () => {
  const first = [{ id: 1 }, { id: 2 }];
  const filtered = [{ id: 2 }, { id: 101 }];
  const selected = changePageSelection(first, filtered, true, 250);
  expect(selected.map((item) => item.id)).toEqual([1, 2, 101]);
  expect(changePageSelection(selected, filtered, false, 250)).toEqual([{ id: 1 }]);
});

it("accepts exactly 250 unique import IDs without silently taking a partial page", () => {
  const selected = Array.from({ length: 249 }, (_, index) => ({ id: index + 1 }));
  expect(changePageSelection(selected, [{ id: 1 }, { id: 250 }], true, 250)).toHaveLength(250);
  expect(changePageSelection(selected, [{ id: 250 }, { id: 251 }], true, 250)).toEqual(selected);
  expect(changePageSelection(selected, [{ id: 0 }], true, 250)).toEqual(selected);
});
