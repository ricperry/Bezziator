import { describe, expect, it } from "vitest";
import { vec } from "../core/vec";
import { wrapWorkspaceScreenPoint } from "./pointerWrap";

describe("workspace pointer wrapping", () => {
  it("wraps over each workspace edge while preserving overshoot", () => {
    const bounds = { width: 100, height: 80 };

    expect(wrapWorkspaceScreenPoint(vec(107, 30), bounds)).toEqual(vec(7, 30));
    expect(wrapWorkspaceScreenPoint(vec(-6, 30), bounds)).toEqual(vec(94, 30));
    expect(wrapWorkspaceScreenPoint(vec(40, 83), bounds)).toEqual(vec(40, 3));
    expect(wrapWorkspaceScreenPoint(vec(40, -9), bounds)).toEqual(vec(40, 71));
  });

  it("wraps points that cross more than one workspace width or height", () => {
    expect(wrapWorkspaceScreenPoint(vec(245, -170), { width: 100, height: 80 })).toEqual(vec(45, 70));
  });
});
