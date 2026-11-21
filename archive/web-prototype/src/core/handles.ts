import type { EditablePath, BezziatorDocument, PathNode, SelectionState, Vec2 } from "./types";
import { clonePath, nextNode, previousNode } from "./document";
import { cloneDocument } from "./document";
import { parseRefKey } from "./refs";
import { add, angleOf, distance, fromAngle, length, normalize, scale, subtract, vec } from "./vec";

export type HandleSide = "in" | "out";
export type NodeType = "free" | "vector" | "smooth" | "symmetrical" | "auto";

export const handleVector = (node: PathNode, side: HandleSide): Vec2 =>
  side === "in" ? node.handleIn : node.handleOut;

export const setHandleVector = (node: PathNode, side: HandleSide, value: Vec2): void => {
  if (side === "in") {
    node.handleIn = value;
  } else {
    node.handleOut = value;
  }
};

export const setHandleBehavior = (node: PathNode, side: HandleSide, behavior: PathNode["handleInBehavior"]): void => {
  if (side === "in") {
    node.handleInBehavior = behavior;
  } else {
    node.handleOutBehavior = behavior;
  }
};

export const oppositeSide = (side: HandleSide): HandleSide => (side === "in" ? "out" : "in");

export const applyPairConstraint = (node: PathNode, editedSide: HandleSide): void => {
  if (node.pairConstraint === "independent") {
    return;
  }
  const edited = handleVector(node, editedSide);
  const opposite = oppositeSide(editedSide);
  const editedLength = length(edited);
  if (editedLength === 0) {
    return;
  }
  if (node.pairConstraint === "symmetrical") {
    setHandleVector(node, opposite, scale(edited, -1));
    return;
  }
  const oppositeLength = length(handleVector(node, opposite));
  setHandleVector(node, opposite, scale(normalize(edited), -oppositeLength));
};

export const moveHandleEndpoint = (
  path: EditablePath,
  nodeId: string,
  side: HandleSide,
  endpoint: Vec2
): EditablePath => {
  const updated = clonePath(path);
  const node = updated.nodes.find((candidate) => candidate.id === nodeId);
  if (!node) {
    return updated;
  }
  setHandleBehavior(node, side, "free");
  setHandleVector(node, side, subtract(endpoint, node.position));
  applyPairConstraint(node, side);
  return updated;
};

export const reshapeSegmentHandles = (
  path: EditablePath,
  startNodeId: string,
  t: number,
  delta: Vec2
): EditablePath => {
  const updated = clonePath(path);
  const startIndex = updated.nodes.findIndex((node) => node.id === startNodeId);
  if (startIndex < 0) {
    return updated;
  }
  const endIndex = startIndex + 1 < updated.nodes.length ? startIndex + 1 : 0;
  if (!updated.closed && endIndex === 0) {
    return updated;
  }
  const start = updated.nodes[startIndex]!;
  const end = updated.nodes[endIndex]!;
  const clampedT = Math.max(0.05, Math.min(0.95, t));
  const oneMinusT = 1 - clampedT;
  const startWeight = 3 * oneMinusT * oneMinusT * clampedT;
  const endWeight = 3 * oneMinusT * clampedT * clampedT;
  const denominator = startWeight * startWeight + endWeight * endWeight;
  if (denominator === 0) {
    return updated;
  }
  setHandleBehavior(start, "out", "free");
  setHandleBehavior(end, "in", "free");
  start.pairConstraint = "independent";
  end.pairConstraint = "independent";
  start.handleOut = add(start.handleOut, scale(delta, startWeight / denominator));
  end.handleIn = add(end.handleIn, scale(delta, endWeight / denominator));
  return updated;
};

export const recomputeVectorHandles = (path: EditablePath): EditablePath => {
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

export const recomputeAutoHandles = (path: EditablePath): EditablePath => {
  const updated = clonePath(path);
  updated.nodes.forEach((node, index) => {
    const prev = previousNode(updated, index);
    const next = nextNode(updated, index);
    const tangent =
      prev && next
        ? normalize(subtract(next.position, prev.position))
        : next
          ? normalize(subtract(next.position, node.position))
          : prev
            ? normalize(subtract(node.position, prev.position))
            : vec();
    if (node.handleInBehavior === "auto") {
      node.handleIn = prev ? scale(tangent, -distance(prev.position, node.position) / 3) : vec();
    }
    if (node.handleOutBehavior === "auto") {
      node.handleOut = next ? scale(tangent, distance(next.position, node.position) / 3) : vec();
    }
  });
  return updated;
};

export const normalizeConstrainedHandles = (path: EditablePath): EditablePath =>
  recomputeAutoHandles(recomputeVectorHandles(path));

export const matchHandleAngle = (
  path: EditablePath,
  handles: Array<{ nodeId: string; side: HandleSide }>,
  active: { nodeId: string; side: HandleSide }
): EditablePath => {
  const updated = clonePath(path);
  const activeNode = updated.nodes.find((node) => node.id === active.nodeId);
  if (!activeNode) {
    return updated;
  }
  const targetAngle = angleOf(handleVector(activeNode, active.side));
  handles.forEach((handle) => {
    const node = updated.nodes.find((candidate) => candidate.id === handle.nodeId);
    if (!node) {
      return;
    }
    const currentLength = length(handleVector(node, handle.side));
    setHandleBehavior(node, handle.side, "free");
    setHandleVector(node, handle.side, fromAngle(targetAngle, currentLength));
    applyPairConstraint(node, handle.side);
  });
  return updated;
};

export const matchHandleLength = (
  path: EditablePath,
  handles: Array<{ nodeId: string; side: HandleSide }>,
  active: { nodeId: string; side: HandleSide }
): EditablePath => {
  const updated = clonePath(path);
  const activeNode = updated.nodes.find((node) => node.id === active.nodeId);
  if (!activeNode) {
    return updated;
  }
  const targetLength = length(handleVector(activeNode, active.side));
  handles.forEach((handle) => {
    const node = updated.nodes.find((candidate) => candidate.id === handle.nodeId);
    if (!node) {
      return;
    }
    const angle = angleOf(handleVector(node, handle.side));
    setHandleBehavior(node, handle.side, "free");
    setHandleVector(node, handle.side, fromAngle(angle, targetLength));
    applyPairConstraint(node, handle.side);
  });
  return updated;
};

export const rotateHandlesBy = (
  path: EditablePath,
  handles: Array<{ nodeId: string; side: HandleSide }>,
  radians: number
): EditablePath => {
  const updated = clonePath(path);
  handles.forEach((handle) => {
    const node = updated.nodes.find((candidate) => candidate.id === handle.nodeId);
    if (!node) {
      return;
    }
    const current = handleVector(node, handle.side);
    setHandleBehavior(node, handle.side, "free");
    setHandleVector(node, handle.side, fromAngle(angleOf(current) + radians, length(current)));
    applyPairConstraint(node, handle.side);
  });
  return updated;
};

export const handleEndpoint = (node: PathNode, side: HandleSide): Vec2 =>
  add(node.position, handleVector(node, side));

export const applyNodeTypeToSelection = (
  document: BezziatorDocument,
  selection: SelectionState,
  nodeType: NodeType
): { document: BezziatorDocument; changedCount: number } => {
  const selectedAnchors = [...selection.selected].flatMap((key) => {
    const ref = parseRefKey(key);
    return ref?.kind === "anchor" ? [{ pathId: ref.pathId, nodeId: ref.nodeId }] : [];
  });
  if (selectedAnchors.length === 0) {
    return { document, changedCount: 0 };
  }
  const selectedByPath = new Map<string, Set<string>>();
  selectedAnchors.forEach((ref) => {
    const ids = selectedByPath.get(ref.pathId) ?? new Set<string>();
    ids.add(ref.nodeId);
    selectedByPath.set(ref.pathId, ids);
  });
  const updated = cloneDocument(document);
  let changedCount = 0;
  updated.paths = updated.paths.map((path) => {
    const nodeIds = selectedByPath.get(path.id);
    if (!nodeIds) {
      return path;
    }
    let nextPath = clonePath(path);
    nextPath.nodes.forEach((node, index) => {
      if (!nodeIds.has(node.id)) {
        return;
      }
      applyNodeType(nextPath, node, index, nodeType);
      changedCount += 1;
    });
    if (nodeType === "vector") {
      nextPath = recomputeVectorHandles(nextPath);
    }
    if (nodeType === "auto") {
      nextPath = recomputeAutoHandles(nextPath);
    }
    return nextPath;
  });
  return { document: updated, changedCount };
};

const applyNodeType = (path: EditablePath, node: PathNode, index: number, nodeType: NodeType): void => {
  const endpoint = endpointHandleSides(path, index);
  if (endpoint) {
    applyEndpointNodeType(node, endpoint.connected, endpoint.dangling, nodeType);
    return;
  }
  if (nodeType === "free") {
    node.handleInBehavior = "free";
    node.handleOutBehavior = "free";
    node.pairConstraint = "independent";
    return;
  }
  if (nodeType === "vector") {
    node.handleInBehavior = "vector";
    node.handleOutBehavior = "vector";
    node.pairConstraint = "independent";
    return;
  }
  if (nodeType === "auto") {
    node.handleInBehavior = "auto";
    node.handleOutBehavior = "auto";
    node.pairConstraint = "smooth";
    return;
  }
  node.handleInBehavior = "free";
  node.handleOutBehavior = "free";
  node.pairConstraint = nodeType;
  alignNodeHandles(path, node, index, nodeType);
};

const applyEndpointNodeType = (
  node: PathNode,
  connected: HandleSide,
  dangling: HandleSide,
  nodeType: NodeType
): void => {
  if (nodeType === "free") {
    node.handleInBehavior = "free";
    node.handleOutBehavior = "free";
    node.pairConstraint = "independent";
    return;
  }
  if (nodeType === "vector") {
    setHandleBehavior(node, dangling, "vector");
    setHandleVector(node, dangling, vec());
    node.pairConstraint = "independent";
    return;
  }
  if (nodeType === "auto") {
    setHandleBehavior(node, dangling, "auto");
    setHandleVector(node, dangling, vec());
    node.pairConstraint = "smooth";
    return;
  }
  node.handleInBehavior = "free";
  node.handleOutBehavior = "free";
  node.pairConstraint = nodeType;
  alignEndpointDanglingHandle(node, connected, dangling, nodeType);
};

const alignEndpointDanglingHandle = (
  node: PathNode,
  connected: HandleSide,
  dangling: HandleSide,
  nodeType: Extract<NodeType, "smooth" | "symmetrical">
): void => {
  const connectedVector = handleVector(node, connected);
  const connectedLength = length(connectedVector);
  if (connectedLength === 0) {
    setHandleVector(node, dangling, vec());
    return;
  }
  const connectedDirection = normalize(connectedVector);
  const danglingLength =
    nodeType === "symmetrical" ? connectedLength : length(handleVector(node, dangling));
  setHandleVector(node, dangling, scale(connectedDirection, -danglingLength));
};

const alignNodeHandles = (
  path: EditablePath,
  node: PathNode,
  index: number,
  nodeType: Extract<NodeType, "smooth" | "symmetrical">
): void => {
  const inLength = length(node.handleIn);
  const outLength = length(node.handleOut);
  const fallback = fallbackTangent(path, node, index);
  const direction =
    outLength > 0 ? normalize(node.handleOut) : inLength > 0 ? scale(normalize(node.handleIn), -1) : fallback;
  if (nodeType === "smooth") {
    node.handleOut = scale(direction, outLength);
    node.handleIn = scale(direction, -inLength);
    return;
  }
  const sharedLength = inLength > 0 && outLength > 0 ? (inLength + outLength) / 2 : Math.max(inLength, outLength);
  node.handleOut = scale(direction, sharedLength);
  node.handleIn = scale(direction, -sharedLength);
};

const fallbackTangent = (path: EditablePath, node: PathNode, index: number): Vec2 => {
  const prev = previousNode(path, index);
  const next = nextNode(path, index);
  if (prev && next) {
    return normalize(subtract(next.position, prev.position));
  }
  if (next) {
    return normalize(subtract(next.position, node.position));
  }
  if (prev) {
    return normalize(subtract(node.position, prev.position));
  }
  return vec(1, 0);
};

const endpointHandleSides = (
  path: EditablePath,
  index: number
): { connected: HandleSide; dangling: HandleSide } | null => {
  if (path.closed) {
    return null;
  }
  if (index === 0) {
    return { connected: "out", dangling: "in" };
  }
  if (index === path.nodes.length - 1) {
    return { connected: "in", dangling: "out" };
  }
  return null;
};
