import { cloneDocument, findNode, findPath, nextNode, nodeIndex } from "./document";
import { applyPairConstraint, setHandleBehavior, setHandleVector } from "./handles";
import { refKey } from "./refs";
import { pathCenter, selectedRefs } from "./selection";
import type { ControlElementRef, BezziatorDocument, PathNode, SelectionState, Vec2 } from "./types";
import { add, boundsCenter, scale, vec } from "./vec";

export type AlignmentOperation =
  | "align-x"
  | "align-y"
  | "space-x"
  | "space-y"
  | "random-x"
  | "random-y";

type Axis = "x" | "y";

type AlignableItem = {
  ref: ControlElementRef;
  point: Vec2;
};

export const applyAlignmentOperation = (
  document: BezziatorDocument,
  selection: SelectionState,
  operation: AlignmentOperation,
  random = Math.random
): { document: BezziatorDocument; changedCount: number } => {
  const items = alignableItems(document, selection);
  if (items.length === 0) {
    return { document, changedCount: 0 };
  }
  const axis: Axis = operation.endsWith("x") ? "x" : "y";
  const deltas = new Map<string, Vec2>();
  if (operation.startsWith("align")) {
    const target = alignmentTarget(document, selection, items)[axis];
    items.forEach((item) => {
      deltas.set(itemKey(item), axisDelta(axis, target - item.point[axis]));
    });
  }
  if (operation.startsWith("space")) {
    const sorted = [...items].sort((a, b) => a.point[axis] - b.point[axis]);
    const min = sorted[0]?.point[axis] ?? 0;
    const max = sorted.at(-1)?.point[axis] ?? min;
    const step = sorted.length <= 1 ? 0 : (max - min) / (sorted.length - 1);
    sorted.forEach((item, index) => {
      deltas.set(itemKey(item), axisDelta(axis, min + step * index - item.point[axis]));
    });
  }
  if (operation.startsWith("random")) {
    const values = items.map((item) => item.point[axis]);
    const min = Math.min(...values);
    const max = Math.max(...values);
    items.forEach((item) => {
      deltas.set(itemKey(item), axisDelta(axis, min + random() * (max - min) - item.point[axis]));
    });
  }
  const updated = cloneDocument(document);
  let changedCount = 0;
  items.forEach((item) => {
    const delta = deltas.get(itemKey(item));
    if (!delta || (delta.x === 0 && delta.y === 0)) {
      return;
    }
    if (translateRef(updated, item.ref, delta)) {
      changedCount += 1;
    }
  });
  return { document: updated, changedCount };
};

const alignableItems = (document: BezziatorDocument, selection: SelectionState): AlignableItem[] =>
  selectedRefs(selection).flatMap((ref) => {
    const point = alignPointForRef(document, ref);
    return point ? [{ ref, point }] : [];
  });

export const alignPointForRef = (document: BezziatorDocument, ref: ControlElementRef): Vec2 | null => {
  const path = findPath(document, ref.pathId);
  if (!path) {
    return null;
  }
  if (ref.kind === "path") {
    return pathCenter(path);
  }
  if (ref.kind === "segment") {
    const startIndex = nodeIndex(path, ref.startNodeId);
    const start = path.nodes[startIndex];
    const end = start ? nextNode(path, startIndex) : null;
    return start && end ? scale(add(start.position, end.position), 0.5) : null;
  }
  const node = findNode(path, ref.nodeId);
  if (!node) {
    return null;
  }
  if (ref.kind === "anchor") {
    return node.position;
  }
  if (ref.kind === "handle-in") {
    return add(node.position, node.handleIn);
  }
  return add(node.position, node.handleOut);
};

const alignmentTarget = (
  document: BezziatorDocument,
  selection: SelectionState,
  items: AlignableItem[]
): Vec2 => {
  if (selection.active) {
    const activePoint = alignPointForRef(document, selection.active);
    if (activePoint) {
      return activePoint;
    }
  }
  return boundsCenter(items.map((item) => item.point));
};

const translateRef = (document: BezziatorDocument, ref: ControlElementRef, delta: Vec2): boolean => {
  const path = findPath(document, ref.pathId);
  if (!path) {
    return false;
  }
  if (ref.kind === "path") {
    path.nodes.forEach((node) => {
      node.position = add(node.position, delta);
    });
    return true;
  }
  if (ref.kind === "segment") {
    const startIndex = nodeIndex(path, ref.startNodeId);
    const start = path.nodes[startIndex];
    const end = start ? nextNode(path, startIndex) : null;
    if (!start || !end) {
      return false;
    }
    start.position = add(start.position, delta);
    end.position = add(end.position, delta);
    return true;
  }
  const node = findNode(path, ref.nodeId);
  if (!node) {
    return false;
  }
  if (ref.kind === "anchor") {
    node.position = add(node.position, delta);
    return true;
  }
  return translateHandle(node, ref.kind === "handle-in" ? "in" : "out", delta);
};

const translateHandle = (node: PathNode, side: "in" | "out", delta: Vec2): boolean => {
  const current = side === "in" ? node.handleIn : node.handleOut;
  setHandleBehavior(node, side, "free");
  setHandleVector(node, side, add(current, delta));
  applyPairConstraint(node, side);
  return true;
};

const axisDelta = (axis: Axis, amount: number): Vec2 => (axis === "x" ? vec(amount, 0) : vec(0, amount));

const itemKey = (item: AlignableItem): string => refKey(item.ref);
