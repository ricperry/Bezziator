import type { ControlElementRef } from "./types";

export const refKey = (ref: ControlElementRef): string => {
  switch (ref.kind) {
    case "path":
      return `path:${ref.pathId}`;
    case "segment":
      return `segment:${ref.pathId}:${ref.startNodeId}`;
    case "anchor":
      return `anchor:${ref.pathId}:${ref.nodeId}`;
    case "handle-in":
      return `handle-in:${ref.pathId}:${ref.nodeId}`;
    case "handle-out":
      return `handle-out:${ref.pathId}:${ref.nodeId}`;
  }
};

export const parseRefKey = (key: string): ControlElementRef | null => {
  const [kind, pathId, nodeId] = key.split(":");
  if (!kind || !pathId) {
    return null;
  }
  if (kind === "path") {
    return { kind, pathId };
  }
  if (!nodeId) {
    return null;
  }
  if (kind === "segment") {
    return { kind, pathId, startNodeId: nodeId };
  }
  if (kind === "anchor" || kind === "handle-in" || kind === "handle-out") {
    return { kind, pathId, nodeId };
  }
  return null;
};

export const sameRef = (a: ControlElementRef, b: ControlElementRef): boolean => refKey(a) === refKey(b);
