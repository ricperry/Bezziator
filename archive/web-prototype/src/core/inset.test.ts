import { describe, expect, it } from "vitest";
import { createNode, createPath } from "./document";
import { applyInsetOffset, beginInset, offsetClosedPath, offsetPath, signedInsetAmount } from "./inset";
import { refKey } from "./refs";
import { distance, vec } from "./vec";

const squarePath = () => {
  const a = createNode(vec(0, 0));
  const b = createNode(vec(100, 0));
  const c = createNode(vec(100, 100));
  const d = createNode(vec(0, 100));
  [a, b, c, d].forEach((node) => {
    node.handleInBehavior = "vector";
    node.handleOutBehavior = "vector";
  });
  a.handleIn = vec(0, 100 / 3);
  a.handleOut = vec(100 / 3, 0);
  b.handleIn = vec(-100 / 3, 0);
  b.handleOut = vec(0, 100 / 3);
  c.handleIn = vec(0, -100 / 3);
  c.handleOut = vec(-100 / 3, 0);
  d.handleIn = vec(100 / 3, 0);
  d.handleOut = vec(0, -100 / 3);
  return createPath([a, b, c, d], true);
};

describe("inset", () => {
  it("generates sampled inward and outward offsets from curve normals", () => {
    const path = squarePath();
    const inset = offsetClosedPath(path, -10);
    const outset = offsetClosedPath(path, 10);

    expect(inset.nodes.length).toBeGreaterThan(path.nodes.length);
    expect(outset.nodes.length).toBeGreaterThan(path.nodes.length);
    expect(bounds(inset.nodes.map((node) => node.position))).toEqual({ minX: 10, minY: 10, maxX: 90, maxY: 90 });
    expect(bounds(outset.nodes.map((node) => node.position))).toEqual({ minX: -10, minY: -10, maxX: 110, maxY: 110 });
    expect(inset.nodes.filter((node) => node.handleInBehavior === "vector" && node.handleOutBehavior === "vector")).toHaveLength(4);
    expect(inset.nodes.some((node) =>
      node.handleInBehavior === "auto" &&
      node.handleOutBehavior === "auto" &&
      node.pairConstraint === "smooth"
    )).toBe(true);
  });

  it("keeps independent free corners on adjacent offset ray intersections", () => {
    const path = squarePath();
    path.nodes.forEach((node) => {
      node.handleIn = vec();
      node.handleOut = vec();
      node.handleInBehavior = "free";
      node.handleOutBehavior = "free";
      node.pairConstraint = "independent";
    });

    const inset = offsetClosedPath(path, -10);

    expect(inset.nodes.some((node) => node.position.x === 10 && node.position.y === 10)).toBe(true);
    expect(inset.nodes.some((node) => node.position.x === 90 && node.position.y === 10)).toBe(true);
    expect(inset.nodes.some((node) => node.position.x === 90 && node.position.y === 90)).toBe(true);
    expect(inset.nodes.some((node) => node.position.x === 10 && node.position.y === 90)).toBe(true);
  });

  it("uses corner handle rays for preserved vector corner offsets", () => {
    const a = createNode(vec(0, 0));
    const b = createNode(vec(100, 40));
    const c = createNode(vec(100, 100));
    const d = createNode(vec(0, 100));
    a.handleOut = vec(80, 0);
    b.handleIn = vec(-20, -10);
    b.handleOut = vec(10, 20);
    c.handleIn = vec(0, -60);
    d.handleOut = vec(0, -60);
    b.handleInBehavior = "vector";
    b.handleOutBehavior = "vector";
    b.pairConstraint = "independent";
    const path = createPath([a, b, c, d], true);

    const outset = offsetClosedPath(path, 10);

    expect(hasPointClose(outset.nodes.map((node) => node.position), vec(107.45356, 32.54644))).toBe(true);
    expect(hasPointClose(outset.nodes.map((node) => node.position), vec(110, -10))).toBe(false);
  });

  it("uses adjacent handle endpoint rays when vector corner handles are collapsed", () => {
    const a = createNode(vec(0, 0));
    const b = createNode(vec(100, 40));
    const c = createNode(vec(100, 100));
    const d = createNode(vec(0, 100));
    a.handleOut = vec(80, 0);
    c.handleIn = vec(20, -30);
    b.handleInBehavior = "vector";
    b.handleOutBehavior = "vector";
    b.pairConstraint = "independent";
    const path = createPath([a, b, c, d], true);

    const outset = offsetClosedPath(path, 10);
    const positions = outset.nodes.map((node) => node.position);

    expect(hasPointClose(positions, vec(108.665847, 34.971014))).toBe(true);
    expect(bounds(positions).maxX).toBeLessThan(130);
  });

  it("duplicates exactly one selected closed path before inset preview", () => {
    const path = squarePath();
    path.id = "square";
    const document = testDocument(path);
    const result = beginInset(document, {
      selected: new Set([refKey({ kind: "path", pathId: "square" })]),
      active: null
    });

    expect(result.changedCount).toBe(1);
    expect(result.document.paths).toHaveLength(2);
    expect(result.document.paths[0]!.id).toBe("square");
    expect(result.document.paths[0]!.nodes.map((node) => node.position)).toEqual(path.nodes.map((node) => node.position));
    expect(result.document.paths[1]!.closed).toBe(true);
    expect([...result.selection.selected]).toEqual([refKey({ kind: "path", pathId: result.document.paths[1]!.id })]);
  });

  it("uses a selected node's closed path as the inset target", () => {
    const path = squarePath();
    path.id = "square";
    path.nodes[0]!.id = "a";
    const document = testDocument(path);

    const result = beginInset(document, {
      selected: new Set([refKey({ kind: "anchor", pathId: "square", nodeId: "a" })]),
      active: null
    });

    expect(result.changedCount).toBe(1);
    expect(result.document.paths).toHaveLength(2);
  });

  it("warns when a selected node belongs to an open path", () => {
    const path = squarePath();
    path.id = "square";
    path.closed = false;
    path.nodes[0]!.id = "a";
    const document = testDocument(path);

    const result = beginInset(document, {
      selected: new Set([refKey({ kind: "anchor", pathId: "square", nodeId: "a" })]),
      active: null
    });

    expect(result.changedCount).toBe(0);
    expect(result.message).toBe("Inset requires one closed path");
    expect(result.document.paths).toHaveLength(1);
  });

  it("duplicates a selected open segment for inset preview", () => {
    const a = createNode(vec(0, 0));
    const b = createNode(vec(100, 0));
    const c = createNode(vec(100, 100));
    a.id = "a";
    b.id = "b";
    c.id = "c";
    a.handleOut = vec(30, -10);
    b.handleIn = vec(-30, 10);
    b.handleOut = vec(0, 30);
    c.handleIn = vec(0, -30);
    const path = createPath([a, b, c], false);
    path.id = "open";
    const document = testDocument(path);

    const result = beginInset(document, {
      selected: new Set([refKey({ kind: "segment", pathId: "open", startNodeId: "a" })]),
      active: null
    });

    expect(result.changedCount).toBe(1);
    expect(result.message).toBe("Inset selected segments");
    expect(result.document.paths).toHaveLength(2);
    expect(result.document.paths[1]!.closed).toBe(false);
    expect(result.document.paths[1]!.nodes).toHaveLength(2);
    expect(result.document.paths[1]!.nodes[0]!.position).toEqual(a.position);
    expect(result.document.paths[1]!.nodes[1]!.position).toEqual(b.position);

    const preview = applyInsetOffset(result.document, result.selection, 10);
    expect(preview.paths[1]!.closed).toBe(false);
    expect(preview.paths[1]!.nodes.length).toBeGreaterThan(2);
    expect(preview.paths[1]!.nodes[0]!.position).not.toEqual(a.position);
    expect(preview.paths[1]!.nodes.at(-1)!.handleOut).toEqual(vec());
  });

  it("duplicates disconnected selected segments as separate inset targets", () => {
    const path = squarePath();
    path.closed = false;
    path.id = "polyline";
    path.nodes.forEach((node, index) => {
      node.id = String.fromCharCode("a".charCodeAt(0) + index);
    });
    const document = testDocument(path);

    const result = beginInset(document, {
      selected: new Set([
        refKey({ kind: "segment", pathId: "polyline", startNodeId: "a" }),
        refKey({ kind: "segment", pathId: "polyline", startNodeId: "c" })
      ]),
      active: null
    });

    expect(result.changedCount).toBe(2);
    expect(result.document.paths).toHaveLength(3);
    expect(result.document.paths[1]!.nodes.map((node) => node.position)).toEqual([
      path.nodes[0]!.position,
      path.nodes[1]!.position
    ]);
    expect(result.document.paths[2]!.nodes.map((node) => node.position)).toEqual([
      path.nodes[2]!.position,
      path.nodes[3]!.position
    ]);
  });

  it("derives negative amounts when the pointer moves toward the pivot", () => {
    expect(signedInsetAmount(vec(100, 50), vec(90, 50), vec(50, 50))).toBe(-10);
    expect(signedInsetAmount(vec(100, 50), vec(115, 50), vec(50, 50))).toBe(15);
  });

  it("offsets curved segments from sampled curve normals", () => {
    const path = squarePath();
    path.nodes[0]!.handleOut = vec(30, 20);
    path.nodes[0]!.handleIn = vec(-10, 40);
    path.nodes[0]!.handleInBehavior = "free";
    path.nodes[0]!.handleOutBehavior = "free";
    path.nodes[0]!.pairConstraint = "smooth";

    const inset = offsetClosedPath(path, -10);

    expect(inset.nodes.length).toBeGreaterThan(path.nodes.length);
    expect(inset.nodes[0]!.position).not.toEqual(path.nodes[0]!.position);
    expect(inset.nodes.some((node) => node.position.x > 0 && node.position.x < 100 && node.position.y > 0 && node.position.y < 100)).toBe(true);
    expect(inset.nodes.some((node) =>
      node.handleInBehavior === "auto" &&
      node.handleOutBehavior === "auto" &&
      node.pairConstraint === "smooth"
    )).toBe(true);
  });

  it("spaces generated offset samples by arc length", () => {
    const a = createNode(vec(0, 0));
    const b = createNode(vec(300, 0));
    a.handleOut = vec(0, 160);
    b.handleIn = vec(0, 160);
    const path = createPath([a, b], false);

    const offset = offsetPath(path, 10);
    const distances = offset.nodes.slice(1).map((node, index) =>
      distance(offset.nodes[index]!.position, node.position)
    );
    const shortest = Math.min(...distances);
    const longest = Math.max(...distances);

    expect(offset.nodes.length).toBeGreaterThanOrEqual(10);
    expect(longest / shortest).toBeLessThan(1.1);
  });

  it("resamples generated nodes against the current offset shape", () => {
    const a = createNode(vec(0, 0));
    const b = createNode(vec(300, 0));
    a.handleOut = vec(0, 220);
    b.handleIn = vec(0, 220);
    const path = createPath([a, b], false);

    const offset = offsetPath(path, 80);
    const distances = offset.nodes.slice(1).map((node, index) =>
      distance(offset.nodes[index]!.position, node.position)
    );
    const shortest = Math.min(...distances);
    const longest = Math.max(...distances);

    expect(offset.nodes.length).toBeGreaterThanOrEqual(10);
    expect(longest / shortest).toBeLessThan(1.1);
  });

  it("optionally dissolves self-crossing offset loops into vector corner nodes", () => {
    const path = polygonPath([
      [0, 0],
      [160, 0],
      [160, 60],
      [90, 60],
      [90, 140],
      [70, 140],
      [70, 60],
      [0, 60]
    ]);

    const normal = offsetPath(path, -35);
    const dissolved = offsetPath(path, -35, { dissolveCrossings: true });

    expect(selfCrossingCount(normal)).toBeGreaterThan(0);
    expect(selfCrossingCount(dissolved)).toBe(0);
    expect(dissolved.nodes.length).toBeLessThan(normal.nodes.length);
    expect(dissolved.nodes.some((node) =>
      node.handleInBehavior === "vector" &&
      node.handleOutBehavior === "vector" &&
      node.pairConstraint === "independent"
    )).toBe(true);
  });
});

const round = (value: number) => Math.round(value * 1e6) / 1e6;

const hasPointClose = (points: ReturnType<typeof vec>[], expected: ReturnType<typeof vec>) =>
  points.some((point) => Math.abs(point.x - expected.x) < 1e-5 && Math.abs(point.y - expected.y) < 1e-5);

const bounds = (points: ReturnType<typeof vec>[]) => ({
  minX: round(Math.min(...points.map((point) => point.x))),
  minY: round(Math.min(...points.map((point) => point.y))),
  maxX: round(Math.max(...points.map((point) => point.x))),
  maxY: round(Math.max(...points.map((point) => point.y)))
});

const polygonPath = (points: number[][]) =>
  createPath(points.map(([x, y]) => {
    const node = createNode(vec(x, y));
    node.handleInBehavior = "vector";
    node.handleOutBehavior = "vector";
    return node;
  }), true);

const selfCrossingCount = (path: ReturnType<typeof squarePath>) => {
  let count = 0;
  const points = path.nodes.map((node) => node.position);
  for (let first = 0; first < points.length; first += 1) {
    const firstNext = (first + 1) % points.length;
    for (let second = first + 1; second < points.length; second += 1) {
      const secondNext = (second + 1) % points.length;
      if (
        Math.abs(first - second) <= 1 ||
        (first === 0 && second === points.length - 1)
      ) {
        continue;
      }
      if (segmentsIntersect(points[first]!, points[firstNext]!, points[second]!, points[secondNext]!)) {
        count += 1;
      }
    }
  }
  return count;
};

const segmentsIntersect = (
  a: ReturnType<typeof vec>,
  b: ReturnType<typeof vec>,
  c: ReturnType<typeof vec>,
  d: ReturnType<typeof vec>
) => {
  const denominator = cross(subtractPoints(b, a), subtractPoints(d, c));
  if (Math.abs(denominator) <= 1e-8) {
    return false;
  }
  const delta = subtractPoints(c, a);
  const firstT = cross(delta, subtractPoints(d, c)) / denominator;
  const secondT = cross(delta, subtractPoints(b, a)) / denominator;
  return firstT > 1e-5 && firstT < 1 - 1e-5 && secondT > 1e-5 && secondT < 1 - 1e-5;
};

const subtractPoints = (a: ReturnType<typeof vec>, b: ReturnType<typeof vec>) => vec(a.x - b.x, a.y - b.y);

const cross = (a: ReturnType<typeof vec>, b: ReturnType<typeof vec>) => a.x * b.y - a.y * b.x;

const testDocument = (path: ReturnType<typeof squarePath>) => ({
  paths: [path],
  page: { width: 200, height: 200 },
  referenceImage: {
    dataUrl: null,
    visible: true,
    locked: true,
    opacity: 0.6,
    position: vec(),
    scale: 1,
    rotation: 0
  }
});
