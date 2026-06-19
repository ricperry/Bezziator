import { describe, expect, it } from "vitest";
import { applyNodeTypeToSelection, applyPairConstraint, matchHandleAngle, matchHandleLength, moveHandleEndpoint } from "./handles";
import { recomputeAutoHandles, recomputeVectorHandles } from "./handles";
import { reshapeSegmentHandles } from "./handles";
import { refKey } from "./refs";
import { makeTestDocument } from "./testUtils";
import { dot, length, vec, vecAlmostEqual } from "./vec";

describe("handle behavior", () => {
  it("free handles remain independent", () => {
    const node = makeTestDocument().paths[0]!.nodes[1]!;
    node.pairConstraint = "independent";
    node.handleIn = vec(-20, 0);
    node.handleOut = vec(20, 10);
    applyPairConstraint(node, "in");
    expect(node.handleOut).toEqual(vec(20, 10));
  });

  it("smooth preserves collinearity and independent lengths", () => {
    const node = makeTestDocument().paths[0]!.nodes[1]!;
    node.pairConstraint = "smooth";
    node.handleIn = vec(-20, 0);
    node.handleOut = vec(60, 10);
    applyPairConstraint(node, "in");
    expect(vecAlmostEqual(node.handleOut, vec(60.828, 0), 1e-3)).toBe(true);
  });

  it("symmetrical preserves collinearity and equal lengths", () => {
    const node = makeTestDocument().paths[0]!.nodes[1]!;
    node.pairConstraint = "symmetrical";
    node.handleIn = vec(-20, 5);
    applyPairConstraint(node, "in");
    expect(node.handleOut).toEqual(vec(20, -5));
  });

  it("vector handles generate exact straight segment handles", () => {
    const path = makeTestDocument().paths[0]!;
    path.nodes[0]!.handleOutBehavior = "vector";
    path.nodes[1]!.handleInBehavior = "vector";
    const updated = recomputeVectorHandles(path);
    expect(updated.nodes[0]!.handleOut).toEqual(vec(30, 0));
    expect(updated.nodes[1]!.handleIn).toEqual(vec(-30, 0));
  });

  it("manual auto editing converts only the edited handle to free", () => {
    const path = makeTestDocument().paths[0]!;
    path.nodes[1]!.handleInBehavior = "auto";
    path.nodes[1]!.handleOutBehavior = "auto";
    const updated = moveHandleEndpoint(path, "b", "in", vec(50, 10));
    expect(updated.nodes[1]!.handleInBehavior).toBe("free");
    expect(updated.nodes[1]!.handleOutBehavior).toBe("auto");
  });

  it("direct segment reshaping adjusts segment handles without moving anchors", () => {
    const path = makeTestDocument().paths[0]!;
    path.nodes[0]!.handleOutBehavior = "vector";
    path.nodes[1]!.handleInBehavior = "auto";
    path.nodes[0]!.pairConstraint = "smooth";
    path.nodes[1]!.pairConstraint = "symmetrical";
    const updated = reshapeSegmentHandles(path, "a", 0.5, vec(0, 30));

    expect(updated.nodes[0]!.position).toEqual(path.nodes[0]!.position);
    expect(updated.nodes[1]!.position).toEqual(path.nodes[1]!.position);
    expect(updated.nodes[0]!.handleOut).not.toEqual(path.nodes[0]!.handleOut);
    expect(updated.nodes[1]!.handleIn).not.toEqual(path.nodes[1]!.handleIn);
    expect(updated.nodes[2]!.handleIn).toEqual(path.nodes[2]!.handleIn);
    expect(updated.nodes[0]!.handleOutBehavior).toBe("free");
    expect(updated.nodes[1]!.handleInBehavior).toBe("free");
    expect(updated.nodes[0]!.pairConstraint).toBe("independent");
    expect(updated.nodes[1]!.pairConstraint).toBe("independent");
  });

  it("auto handles recompute after neighboring anchors move", () => {
    const path = makeTestDocument().paths[0]!;
    path.nodes[1]!.handleOutBehavior = "auto";
    const before = recomputeAutoHandles(path).nodes[1]!.handleOut;
    path.nodes[2]!.position = vec(180, 120);
    const after = recomputeAutoHandles(path).nodes[1]!.handleOut;
    expect(after).not.toEqual(before);
  });
});

describe("handle utilities", () => {
  it("matches lengths without changing angles", () => {
    const path = makeTestDocument().paths[0]!;
    const updated = matchHandleLength(path, [{ nodeId: "c", side: "in" }], { nodeId: "a", side: "out" });
    expect(Math.round(length(updated.nodes[2]!.handleIn))).toBe(30);
  });

  it("matches angles without changing lengths", () => {
    const path = makeTestDocument().paths[0]!;
    const originalLength = length(path.nodes[2]!.handleIn);
    const updated = matchHandleAngle(path, [{ nodeId: "c", side: "in" }], { nodeId: "a", side: "out" });
    expect(Math.round(length(updated.nodes[2]!.handleIn))).toBe(Math.round(originalLength));
  });
});

describe("node type conversion", () => {
  const anchorSelection = {
    selected: new Set([refKey({ kind: "anchor", pathId: "path", nodeId: "b" })]),
    active: { kind: "anchor", pathId: "path", nodeId: "b" } as const
  };

  it("sets selected nodes to free while preserving handles", () => {
    const document = makeTestDocument();
    const before = document.paths[0]!.nodes[1]!.handleOut;
    const result = applyNodeTypeToSelection(document, anchorSelection, "free");
    const node = result.document.paths[0]!.nodes[1]!;
    expect(result.changedCount).toBe(1);
    expect(node.pairConstraint).toBe("independent");
    expect(node.handleOut).toEqual(before);
  });

  it("sets selected nodes to vector and recomputes canonical handles", () => {
    const document = makeTestDocument();
    const result = applyNodeTypeToSelection(document, anchorSelection, "vector");
    const node = result.document.paths[0]!.nodes[1]!;
    expect(node.handleInBehavior).toBe("vector");
    expect(node.handleOutBehavior).toBe("vector");
    expect(node.handleIn).toEqual(vec(-30, 0));
    expect(node.handleOut).toEqual(vec(30, 20));
  });

  it("sets selected nodes to smooth and aligns handles without equalizing lengths", () => {
    const document = makeTestDocument();
    const originalInLength = length(document.paths[0]!.nodes[1]!.handleIn);
    const originalOutLength = length(document.paths[0]!.nodes[1]!.handleOut);
    const result = applyNodeTypeToSelection(document, anchorSelection, "smooth");
    const node = result.document.paths[0]!.nodes[1]!;
    expect(node.pairConstraint).toBe("smooth");
    expect(Math.round(length(node.handleIn))).toBe(Math.round(originalInLength));
    expect(Math.round(length(node.handleOut))).toBe(Math.round(originalOutLength));
    expect(vecAlmostEqual(node.handleIn, vec(-24.961, -16.641), 1e-3)).toBe(true);
  });

  it("sets selected nodes to symmetrical and equalizes handle lengths", () => {
    const document = makeTestDocument();
    const result = applyNodeTypeToSelection(document, anchorSelection, "symmetrical");
    const node = result.document.paths[0]!.nodes[1]!;
    expect(node.pairConstraint).toBe("symmetrical");
    expect(Math.round(length(node.handleIn))).toBe(Math.round(length(node.handleOut)));
  });

  it("sets selected nodes to auto and recomputes auto handles", () => {
    const document = makeTestDocument();
    const result = applyNodeTypeToSelection(document, anchorSelection, "auto");
    const node = result.document.paths[0]!.nodes[1]!;
    expect(node.handleInBehavior).toBe("auto");
    expect(node.handleOutBehavior).toBe("auto");
    expect(node.pairConstraint).toBe("smooth");
    expect(node.handleOut).not.toEqual(vec(30, 20));
  });

  it("preserves the connected handle when converting a first endpoint to symmetrical", () => {
    const document = makeTestDocument();
    const first = document.paths[0]!.nodes[0]!;
    first.handleIn = vec(10, 50);
    first.handleOut = vec(30, 0);
    const result = applyNodeTypeToSelection(
      document,
      {
        selected: new Set([refKey({ kind: "anchor", pathId: "path", nodeId: "a" })]),
        active: null
      },
      "symmetrical"
    );
    const node = result.document.paths[0]!.nodes[0]!;
    expect(node.handleOut).toEqual(vec(30, 0));
    expect(vecAlmostEqual(node.handleIn, vec(-30, 0))).toBe(true);
    expect(node.pairConstraint).toBe("symmetrical");
  });

  it("preserves the connected handle when converting a last endpoint to smooth", () => {
    const document = makeTestDocument();
    const last = document.paths[0]!.nodes[2]!;
    last.handleIn = vec(-30, -20);
    last.handleOut = vec(40, 50);
    const result = applyNodeTypeToSelection(
      document,
      {
        selected: new Set([refKey({ kind: "anchor", pathId: "path", nodeId: "c" })]),
        active: null
      },
      "smooth"
    );
    const node = result.document.paths[0]!.nodes[2]!;
    expect(node.handleIn).toEqual(vec(-30, -20));
    expect(Math.round(length(node.handleOut))).toBe(Math.round(length(vec(40, 50))));
    expect(Math.abs(node.handleIn.x * node.handleOut.y - node.handleIn.y * node.handleOut.x)).toBeLessThan(1e-6);
    expect(dot(node.handleIn, node.handleOut)).toBeLessThan(0);
    expect(node.pairConstraint).toBe("smooth");
  });

  it("does not recompute the connected endpoint handle when setting vector or auto", () => {
    const document = makeTestDocument();
    const originalOut = document.paths[0]!.nodes[0]!.handleOut;
    const vectorResult = applyNodeTypeToSelection(
      document,
      {
        selected: new Set([refKey({ kind: "anchor", pathId: "path", nodeId: "a" })]),
        active: null
      },
      "vector"
    );
    expect(vectorResult.document.paths[0]!.nodes[0]!.handleOut).toEqual(originalOut);

    const autoResult = applyNodeTypeToSelection(
      document,
      {
        selected: new Set([refKey({ kind: "anchor", pathId: "path", nodeId: "a" })]),
        active: null
      },
      "auto"
    );
    expect(autoResult.document.paths[0]!.nodes[0]!.handleOut).toEqual(originalOut);
  });
});
