import { describe, expect, it } from "vitest";
import { createEmptyDocument, createNode, createPath } from "./document";
import { refKey } from "./refs";
import { simplifySelection, simplifyToleranceFromDrag } from "./simplify";
import type { BezziatorDocument } from "./types";
import { vec } from "./vec";

describe("curve simplification", () => {
  it("reduces redundant colinear nodes without exceeding tolerance", () => {
    const document = lineDocument(7);
    const path = document.paths[0]!;
    const selection = {
      selected: new Set([refKey({ kind: "path", pathId: path.id })]),
      active: { kind: "path" as const, pathId: path.id }
    };

    const result = simplifySelection(document, selection, 0.01);

    expect(result.changedCount).toBe(1);
    expect(result.document.paths[0]!.nodes).toHaveLength(2);
    expect(result.removedNodeCount).toBe(5);
    expect(result.maxDeviation).toBeLessThanOrEqual(0.01);
  });

  it("uses a conservative nonzero tolerance before the pointer moves", () => {
    const document = lineDocument(5);
    const path = document.paths[0]!;
    const selection = {
      selected: new Set([refKey({ kind: "path", pathId: path.id })]),
      active: { kind: "path" as const, pathId: path.id }
    };

    const start = simplifyToleranceFromDrag(document, selection, 0);
    const dragged = simplifyToleranceFromDrag(document, selection, 240);

    expect(start).toBeGreaterThan(0);
    expect(start).toBeLessThan(0.2);
    expect(dragged).toBeGreaterThan(start);
  });
});

const lineDocument = (count: number): BezziatorDocument => ({
  ...createEmptyDocument(),
  paths: [
    createPath(
      Array.from({ length: count }, (_, index) => {
        const node = createNode(vec(index * 20, 100));
        node.handleInBehavior = "vector";
        node.handleOutBehavior = "vector";
        return node;
      }),
      false
    )
  ]
});
