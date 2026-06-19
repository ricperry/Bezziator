import type { EditablePath, BezziatorDocument, PathNode } from "./types";
import { scale, subtract, vec } from "./vec";

let nextId = 1;

export const createId = (prefix: string): string => {
  const id = `${prefix}-${nextId}`;
  nextId += 1;
  return id;
};

export const cloneDocument = (document: BezziatorDocument): BezziatorDocument =>
  globalThis.structuredClone(document) as BezziatorDocument;

export const normalizeDocument = (document: BezziatorDocument): BezziatorDocument => {
  const referenceImage = document.referenceImage ?? emptyReferenceImage();
  return {
    ...document,
    referenceImage: {
      ...emptyReferenceImage(),
      ...referenceImage,
      rotation: referenceImage.rotation ?? 0
    }
  };
};

export const createNode = (position = vec()): PathNode => ({
  id: createId("node"),
  position,
  handleIn: vec(),
  handleOut: vec(),
  handleInBehavior: "free",
  handleOutBehavior: "free",
  pairConstraint: "independent"
});

export const createPath = (nodes: PathNode[], closed = false): EditablePath => ({
  id: createId("path"),
  nodes,
  closed,
  fill: "transparent",
  stroke: "#dbe5ff",
  strokeWidth: 2
});

export type PrimitiveShape = "line" | "triangle" | "square" | "circle";

export const emptyReferenceImage = () => ({
  dataUrl: null,
  visible: true,
  locked: true,
  opacity: 0.6,
  position: vec(),
  scale: 1,
  rotation: 0
});

export const createEmptyDocument = (): BezziatorDocument => ({
  paths: [],
  page: {
    width: 1024,
    height: 768
  },
  referenceImage: emptyReferenceImage()
});

export const createSamplePath = (): EditablePath => {
  const a = createNode(vec(220, 420));
  const b = createNode(vec(420, 240));
  const c = createNode(vec(660, 420));
  a.handleOut = vec(80, -150);
  b.handleIn = vec(-120, 0);
  b.handleOut = vec(120, 0);
  c.handleIn = vec(-80, -150);
  b.pairConstraint = "smooth";
  return createPath([a, b, c], false);
};

export const createPrimitivePath = (shape: PrimitiveShape): EditablePath => {
  if (shape === "line") {
    return createLinePath();
  }
  if (shape === "triangle") {
    return createPolygonPath([
      vec(512, 284),
      vec(372, 524),
      vec(652, 524)
    ]);
  }
  if (shape === "square") {
    return createPolygonPath([
      vec(392, 264),
      vec(632, 264),
      vec(632, 504),
      vec(392, 504)
    ]);
  }
  return createCirclePath();
};

const createLinePath = (): EditablePath => {
  const start = createNode(vec(392, 384));
  const end = createNode(vec(632, 384));
  start.handleOutBehavior = "vector";
  end.handleInBehavior = "vector";
  return setCanonicalVectorHandles(createPath([start, end], false));
};

const createPolygonPath = (points: Array<ReturnType<typeof vec>>): EditablePath => {
  const nodes = points.map((point) => {
    const node = createNode(point);
    node.handleInBehavior = "vector";
    node.handleOutBehavior = "vector";
    return node;
  });
  return setCanonicalVectorHandles(createPath(nodes, true));
};

const createCirclePath = (): EditablePath => {
  const center = vec(512, 384);
  const radius = 120;
  const handle = radius * 0.5522847498307936;
  const top = createNode(vec(center.x, center.y - radius));
  const right = createNode(vec(center.x + radius, center.y));
  const bottom = createNode(vec(center.x, center.y + radius));
  const left = createNode(vec(center.x - radius, center.y));
  top.handleIn = vec(-handle, 0);
  top.handleOut = vec(handle, 0);
  right.handleIn = vec(0, -handle);
  right.handleOut = vec(0, handle);
  bottom.handleIn = vec(handle, 0);
  bottom.handleOut = vec(-handle, 0);
  left.handleIn = vec(0, handle);
  left.handleOut = vec(0, -handle);
  [top, right, bottom, left].forEach((node) => {
    node.pairConstraint = "smooth";
  });
  return createPath([top, right, bottom, left], true);
};

export const createSampleDocument = (): BezziatorDocument => ({
  ...createEmptyDocument(),
  paths: [createSamplePath()]
});

export const findPath = (document: BezziatorDocument, pathId: string): EditablePath | undefined =>
  document.paths.find((path) => path.id === pathId);

export const findNode = (path: EditablePath, nodeId: string): PathNode | undefined =>
  path.nodes.find((node) => node.id === nodeId);

export const nodeIndex = (path: EditablePath, nodeId: string): number =>
  path.nodes.findIndex((node) => node.id === nodeId);

export const nextNode = (path: EditablePath, index: number): PathNode | null => {
  if (index < path.nodes.length - 1) {
    return path.nodes[index + 1] ?? null;
  }
  return path.closed ? path.nodes[0] ?? null : null;
};

export const previousNode = (path: EditablePath, index: number): PathNode | null => {
  if (index > 0) {
    return path.nodes[index - 1] ?? null;
  }
  return path.closed ? path.nodes[path.nodes.length - 1] ?? null : null;
};

export const setCanonicalVectorHandles = (path: EditablePath): EditablePath => {
  const updated = clonePath(path);
  updated.nodes.forEach((node, index) => {
    const prev = previousNode(updated, index);
    const next = nextNode(updated, index);
    if (prev && node.handleInBehavior === "vector") {
      node.handleIn = scale(subtract(prev.position, node.position), 1 / 3);
    }
    if (next && node.handleOutBehavior === "vector") {
      node.handleOut = scale(subtract(next.position, node.position), 1 / 3);
    }
  });
  return updated;
};

export const clonePath = (path: EditablePath): EditablePath =>
  globalThis.structuredClone(path) as EditablePath;
