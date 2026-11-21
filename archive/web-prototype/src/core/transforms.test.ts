import { describe, expect, it } from "vitest";
import { createNode, createPath, createPrimitivePath } from "./document";
import { pushHistory } from "./history";
import { refKey } from "./refs";
import { applyTransform, applyTransformWithWarnings } from "./transforms";
import type { SelectionState } from "./types";
import { makeTestDocument } from "./testUtils";
import { distance, dot, length, vec, vecAlmostEqual } from "./vec";

const selection = (...keys: string[]): SelectionState => ({
  selected: new Set(keys),
  active: null
});

describe("transforms", () => {
  it("previews from captured starting geometry", () => {
    const document = makeTestDocument();
    const selected = selection(refKey({ kind: "anchor", pathId: "path", nodeId: "a" }));
    const once = applyTransform(document, selected, {
      kind: "move",
      delta: vec(10, 0),
      pivotMode: "selection-median",
      cursor: vec()
    });
    const twicePreview = applyTransform(document, selected, {
      kind: "move",
      delta: vec(20, 0),
      pivotMode: "selection-median",
      cursor: vec()
    });
    expect(once.paths[0]!.nodes[0]!.position).toEqual(vec(10, 0));
    expect(twicePreview.paths[0]!.nodes[0]!.position).toEqual(vec(20, 0));
  });

  it("rotates multiple handles around individual origins and preserves lengths", () => {
    const document = makeTestDocument();
    const selected = selection(
      refKey({ kind: "handle-out", pathId: "path", nodeId: "a" }),
      refKey({ kind: "handle-in", pathId: "path", nodeId: "b" })
    );
    const updated = applyTransform(document, selected, {
      kind: "rotate",
      angleRadians: Math.PI / 2,
      pivotMode: "individual-origins",
      cursor: vec()
    });
    expect(vecAlmostEqual(updated.paths[0]!.nodes[0]!.handleOut, vec(0, 30))).toBe(true);
    expect(vecAlmostEqual(updated.paths[0]!.nodes[1]!.handleIn, vec(0, -30))).toBe(true);
  });

  it("avoids double transforms for mixed anchor and handle selections", () => {
    const document = makeTestDocument();
    const selected = selection(
      refKey({ kind: "anchor", pathId: "path", nodeId: "a" }),
      refKey({ kind: "handle-out", pathId: "path", nodeId: "a" })
    );
    const updated = applyTransform(document, selected, {
      kind: "move",
      delta: vec(10, 10),
      pivotMode: "selection-median",
      cursor: vec()
    });
    expect(updated.paths[0]!.nodes[0]!.position).toEqual(vec(10, 10));
    expect(updated.paths[0]!.nodes[0]!.handleOut).toEqual(vec(30, 0));
  });

  it("rotates attached handles when only anchors are selected", () => {
    const document = makeTestDocument();
    const selected = selection(refKey({ kind: "anchor", pathId: "path", nodeId: "b" }));
    const updated = applyTransform(document, selected, {
      kind: "rotate",
      angleRadians: Math.PI / 2,
      pivotMode: "2d-cursor",
      cursor: vec(90, 0)
    });
    expect(updated.paths[0]!.nodes[1]!.position).toEqual(vec(90, 0));
    expect(vecAlmostEqual(updated.paths[0]!.nodes[1]!.handleIn, vec(0, -30))).toBe(true);
    expect(vecAlmostEqual(updated.paths[0]!.nodes[1]!.handleOut, vec(-20, 30))).toBe(true);
  });

  it("scales attached handles when only anchors are selected", () => {
    const document = makeTestDocument();
    const selected = selection(refKey({ kind: "anchor", pathId: "path", nodeId: "b" }));
    const updated = applyTransform(document, selected, {
      kind: "scale",
      scaleFactor: 2,
      pivotMode: "2d-cursor",
      cursor: vec(90, 0)
    });
    expect(updated.paths[0]!.nodes[1]!.position).toEqual(vec(90, 0));
    expect(updated.paths[0]!.nodes[1]!.handleIn).toEqual(vec(-60, 0));
    expect(updated.paths[0]!.nodes[1]!.handleOut).toEqual(vec(60, 40));
  });

  it("scales a selected segment around both endpoint anchors and includes its curve handles", () => {
    const document = makeTestDocument();
    const selected = selection(refKey({ kind: "segment", pathId: "path", startNodeId: "a" }));
    const updated = applyTransform(document, selected, {
      kind: "scale",
      scaleFactor: 2,
      pivotMode: "selection-median",
      cursor: vec()
    });

    expect(updated.paths[0]!.nodes[0]!.position).toEqual(vec(-45, 0));
    expect(updated.paths[0]!.nodes[0]!.handleOut).toEqual(vec(60, 0));
    expect(updated.paths[0]!.nodes[1]!.position).toEqual(vec(135, 0));
    expect(updated.paths[0]!.nodes[1]!.handleIn).toEqual(vec(-60, 0));
    expect(updated.paths[0]!.nodes[1]!.handleOut).toEqual(vec(30, 20));
  });

  it("converts edited vector handles to free", () => {
    const document = makeTestDocument();
    document.paths[0]!.nodes[0]!.handleOutBehavior = "vector";
    const selected = selection(refKey({ kind: "handle-out", pathId: "path", nodeId: "a" }));
    const updated = applyTransform(document, selected, {
      kind: "move",
      delta: vec(0, 20),
      pivotMode: "selection-median",
      cursor: vec()
    });
    expect(updated.paths[0]!.nodes[0]!.handleOutBehavior).toBe("free");
  });

  it("applies proportional move by geometric distance instead of path order", () => {
    const a = createNode(vec(0, 0));
    const b = createNode(vec(1000, 0));
    const c = createNode(vec(10, 0));
    a.id = "a";
    b.id = "b";
    c.id = "c";
    const path = createPath([a, b, c], false);
    path.id = "path";
    const document = {
      ...makeTestDocument(),
      paths: [path]
    };
    const selected = selection(refKey({ kind: "anchor", pathId: "path", nodeId: "a" }));

    const updated = applyTransform(document, selected, {
      kind: "move",
      delta: vec(10, 0),
      pivotMode: "selection-median",
      cursor: vec(),
      proportional: {
        enabled: true,
        radius: 20,
        falloff: "linear",
        connectedOnly: true
      }
    });

    expect(updated.paths[0]!.nodes[0]!.position).toEqual(vec(10, 0));
    expect(updated.paths[0]!.nodes[1]!.position).toEqual(vec(1000, 0));
    expect(updated.paths[0]!.nodes[2]!.position).toEqual(vec(15, 0));
  });

  it("preserves selected handle angle while changing only magnitude", () => {
    const document = makeTestDocument();
    const original = document.paths[0]!.nodes[1]!.handleOut;
    const selected = selection(refKey({ kind: "handle-out", pathId: "path", nodeId: "b" }));
    const updated = applyTransform(document, selected, {
      kind: "move",
      delta: vec(0, 80),
      pivotMode: "selection-median",
      cursor: vec(),
      preserveHandleAngle: true
    });
    const transformed = updated.paths[0]!.nodes[1]!.handleOut;
    const cross = original.x * transformed.y - original.y * transformed.x;
    expect(Math.abs(cross)).toBeLessThan(1e-6);
    expect(dot(original, transformed)).toBeGreaterThanOrEqual(0);
    expect(length(transformed)).not.toBe(length(original));
  });

  it("locks handle movement to the original angle and allows crossing the node", () => {
    const document = makeTestDocument();
    const original = document.paths[0]!.nodes[1]!.handleOut;
    const selected = selection(refKey({ kind: "handle-out", pathId: "path", nodeId: "b" }));
    const updated = applyTransform(document, selected, {
      kind: "move",
      delta: vec(-120, -120),
      pivotMode: "selection-median",
      cursor: vec(),
      moveConstraint: "handle-angle"
    });
    const transformed = updated.paths[0]!.nodes[1]!.handleOut;
    const cross = original.x * transformed.y - original.y * transformed.x;
    expect(Math.abs(cross)).toBeLessThan(1e-6);
    expect(dot(original, transformed)).toBeLessThan(0);
  });

  it("locks handle movement to the original length while allowing angle changes", () => {
    const document = makeTestDocument();
    const original = document.paths[0]!.nodes[1]!.handleOut;
    const selected = selection(refKey({ kind: "handle-out", pathId: "path", nodeId: "b" }));
    const updated = applyTransform(document, selected, {
      kind: "move",
      delta: vec(-20, 80),
      pivotMode: "selection-median",
      cursor: vec(),
      moveConstraint: "handle-length"
    });
    const transformed = updated.paths[0]!.nodes[1]!.handleOut;
    expect(length(transformed)).toBeCloseTo(length(original));
    expect(vecAlmostEqual(transformed, original)).toBe(false);
  });

  it("constrains node movement along the local normal without recalculating handles", () => {
    const a = createNode(vec(0, 0));
    const b = createNode(vec(100, 0));
    const c = createNode(vec(200, 0));
    a.id = "a";
    b.id = "b";
    c.id = "c";
    a.handleOut = vec(30, 0);
    b.handleIn = vec(-30, 0);
    b.handleOut = vec(30, 0);
    c.handleIn = vec(-30, 0);
    const path = createPath([a, b, c], false);
    path.id = "path";
    const document = { ...makeTestDocument(), paths: [path] };
    const selected = selection(refKey({ kind: "anchor", pathId: "path", nodeId: "b" }));
    const updated = applyTransform(document, selected, {
      kind: "move",
      delta: vec(50, 30),
      pivotMode: "selection-median",
      cursor: vec(),
      moveConstraint: "node-normal"
    });

    expect(updated.paths[0]!.nodes[1]!.position).toEqual(vec(100, 30));
    expect(updated.paths[0]!.nodes[1]!.handleIn).toEqual(vec(-30, 0));
    expect(updated.paths[0]!.nodes[1]!.handleOut).toEqual(vec(30, 0));
  });

  it("slides a node along its curve and recalculates adjacent handles", () => {
    const document = makeTestDocument();
    const original = document.paths[0]!;
    const selected = selection(refKey({ kind: "anchor", pathId: "path", nodeId: "b" }));
    const updated = applyTransform(document, selected, {
      kind: "move",
      delta: vec(60, 40),
      pivotMode: "selection-median",
      cursor: vec(),
      moveConstraint: "node-curve-slide"
    });
    const path = updated.paths[0]!;

    expect(path.nodes[0]!.position).toEqual(original.nodes[0]!.position);
    expect(path.nodes[2]!.position).toEqual(original.nodes[2]!.position);
    expect(path.nodes[1]!.position).not.toEqual(original.nodes[1]!.position);
    expect(path.nodes[1]!.handleIn).not.toEqual(original.nodes[1]!.handleIn);
    expect(path.nodes[1]!.handleOut).not.toEqual(original.nodes[1]!.handleOut);
  });

  it("keeps curve-slide handle changes small near the original point", () => {
    const document = makeTestDocument();
    const original = document.paths[0]!;
    const selected = selection(refKey({ kind: "anchor", pathId: "path", nodeId: "b" }));
    const forward = applyTransform(document, selected, {
      kind: "move",
      delta: vec(0.5, 0.2),
      pivotMode: "selection-median",
      cursor: vec(),
      moveConstraint: "node-curve-slide"
    }).paths[0]!;
    const backward = applyTransform(document, selected, {
      kind: "move",
      delta: vec(-0.5, -0.2),
      pivotMode: "selection-median",
      cursor: vec(),
      moveConstraint: "node-curve-slide"
    }).paths[0]!;

    expect(distance(forward.nodes[1]!.handleIn, original.nodes[1]!.handleIn)).toBeLessThan(2);
    expect(distance(backward.nodes[1]!.handleOut, original.nodes[1]!.handleOut)).toBeLessThan(2);
  });

  it("uses the opposite cubic to recalculate trailing handles when sliding forward", () => {
    const document = makeTestDocument();
    const original = document.paths[0]!;
    const selected = selection(refKey({ kind: "anchor", pathId: "path", nodeId: "b" }));
    const updated = applyTransform(document, selected, {
      kind: "move",
      delta: vec(60, 40),
      pivotMode: "selection-median",
      cursor: vec(),
      moveConstraint: "node-curve-slide"
    });
    const path = updated.paths[0]!;

    expect(path.nodes[0]!.handleOut).not.toEqual(original.nodes[0]!.handleOut);
    expect(path.nodes[1]!.handleIn).not.toEqual(original.nodes[1]!.handleIn);
  });

  it("uses the opposite cubic to recalculate trailing handles when sliding backward", () => {
    const document = makeTestDocument();
    const original = document.paths[0]!;
    const selected = selection(refKey({ kind: "anchor", pathId: "path", nodeId: "b" }));
    const updated = applyTransform(document, selected, {
      kind: "move",
      delta: vec(-60, -40),
      pivotMode: "selection-median",
      cursor: vec(),
      moveConstraint: "node-curve-slide"
    });
    const path = updated.paths[0]!;

    expect(path.nodes[1]!.handleOut).not.toEqual(original.nodes[1]!.handleOut);
    expect(path.nodes[2]!.handleIn).not.toEqual(original.nodes[2]!.handleIn);
  });

  it("keeps a smooth node colinear while sliding along the curve", () => {
    const document = makeTestDocument();
    const node = document.paths[0]!.nodes[1]!;
    node.pairConstraint = "smooth";
    node.handleIn = vec(-30, 0);
    node.handleOut = vec(30, 0);
    const selected = selection(refKey({ kind: "anchor", pathId: "path", nodeId: "b" }));
    const updated = applyTransform(document, selected, {
      kind: "move",
      delta: vec(60, 40),
      pivotMode: "selection-median",
      cursor: vec(),
      moveConstraint: "node-curve-slide"
    });
    const moved = updated.paths[0]!.nodes[1]!;
    const cross = moved.handleIn.x * moved.handleOut.y - moved.handleIn.y * moved.handleOut.x;

    expect(Math.abs(cross)).toBeLessThan(1e-6 * length(moved.handleIn) * length(moved.handleOut));
    expect(dot(moved.handleIn, moved.handleOut)).toBeLessThan(0);
  });

  it("keeps the moved smooth node trailing handle visible while sliding backward", () => {
    const document = makeTestDocument();
    const node = document.paths[0]!.nodes[1]!;
    node.pairConstraint = "smooth";
    node.handleIn = vec(-30, 0);
    node.handleOut = vec(30, 0);
    const selected = selection(refKey({ kind: "anchor", pathId: "path", nodeId: "b" }));
    const updated = applyTransform(document, selected, {
      kind: "move",
      delta: vec(-60, -40),
      pivotMode: "selection-median",
      cursor: vec(),
      moveConstraint: "node-curve-slide"
    });
    const moved = updated.paths[0]!.nodes[1]!;

    expect(length(moved.handleOut)).toBeGreaterThan(1);
    expect(length(moved.handleIn)).toBeGreaterThan(1);
  });

  it("fits a longer trailing arc when sliding a smooth circle node", () => {
    const circle = createPrimitivePath("circle");
    circle.id = "circle";
    const document = { ...makeTestDocument(), paths: [circle] };
    const top = circle.nodes[0]!;
    const originalTrailingLength = length(top.handleIn);
    const selected = selection(refKey({ kind: "anchor", pathId: "circle", nodeId: top.id }));
    const updated = applyTransform(document, selected, {
      kind: "move",
      delta: vec(80, 0),
      pivotMode: "selection-median",
      cursor: vec(),
      moveConstraint: "node-curve-slide"
    });
    const moved = updated.paths[0]!.nodes[0]!;

    expect(length(moved.handleIn)).toBeGreaterThan(originalTrailingLength);
  });

  it("keeps a symmetrical node mirrored while sliding along the curve", () => {
    const document = makeTestDocument();
    const node = document.paths[0]!.nodes[1]!;
    node.pairConstraint = "symmetrical";
    node.handleIn = vec(-30, 0);
    node.handleOut = vec(30, 0);
    const selected = selection(refKey({ kind: "anchor", pathId: "path", nodeId: "b" }));
    const updated = applyTransform(document, selected, {
      kind: "move",
      delta: vec(60, 40),
      pivotMode: "selection-median",
      cursor: vec(),
      moveConstraint: "node-curve-slide"
    });
    const moved = updated.paths[0]!.nodes[1]!;

    expect(vecAlmostEqual(moved.handleIn, { x: -moved.handleOut.x, y: -moved.handleOut.y })).toBe(true);
  });

  it("converts constrained nodes to free when transformed handles break linearity", () => {
    const document = makeTestDocument();
    const node = document.paths[0]!.nodes[1]!;
    node.pairConstraint = "smooth";
    node.handleIn = vec(-30, 0);
    node.handleOut = vec(30, 0);
    const selected = selection(
      refKey({ kind: "handle-in", pathId: "path", nodeId: "b" }),
      refKey({ kind: "handle-out", pathId: "path", nodeId: "b" })
    );
    const result = applyTransformWithWarnings(document, selected, {
      kind: "scale",
      scaleFactor: 2,
      pivotMode: "2d-cursor",
      cursor: vec(90, 20)
    });
    expect(result.document.paths[0]!.nodes[1]!.pairConstraint).toBe("independent");
    expect(result.warnings).toEqual([
      {
        kind: "node-constraint-conversion",
        from: "smooth",
        to: "free",
        count: 1
      }
    ]);
  });

  it("confirmed modal operations can be represented as one undo entry", () => {
    const before = makeTestDocument();
    const after = applyTransform(before, selection(refKey({ kind: "anchor", pathId: "path", nodeId: "a" })), {
      kind: "move",
      delta: vec(5, 0),
      pivotMode: "selection-median",
      cursor: vec()
    });
    const history = pushHistory({ undoStack: [], redoStack: [] }, "move", before, after);
    expect(history.undoStack).toHaveLength(1);
  });
});
