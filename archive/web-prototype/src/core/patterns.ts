import type { ControlElementRef, EditablePath } from "./types";

export type PatternKind =
  | "incoming"
  | "outgoing"
  | "anchors-even"
  | "anchors-odd"
  | "incoming-even"
  | "incoming-odd"
  | "outgoing-even"
  | "outgoing-odd";

export const patternedSelection = (path: EditablePath, pattern: PatternKind): ControlElementRef[] =>
  path.nodes.flatMap<ControlElementRef>((node, index) => {
    const parity = index % 2 === 0 ? "even" : "odd";
    if (pattern === "incoming" || pattern === `incoming-${parity}`) {
      return [{ kind: "handle-in", pathId: path.id, nodeId: node.id } satisfies ControlElementRef];
    }
    if (pattern === "outgoing" || pattern === `outgoing-${parity}`) {
      return [{ kind: "handle-out", pathId: path.id, nodeId: node.id } satisfies ControlElementRef];
    }
    if (pattern === `anchors-${parity}`) {
      return [{ kind: "anchor", pathId: path.id, nodeId: node.id } satisfies ControlElementRef];
    }
    return [];
  });

export const everyNthSelection = (
  path: EditablePath,
  element: "anchor" | "handle-in" | "handle-out",
  n: number,
  offset = 0
): ControlElementRef[] => {
  const step = Math.max(1, Math.floor(n));
  return path.nodes.flatMap<ControlElementRef>((node, index) =>
    (index - offset) % step === 0 ? [{ kind: element, pathId: path.id, nodeId: node.id } as ControlElementRef] : []
  );
};

export const reversePathDirection = (path: EditablePath): EditablePath => ({
  ...path,
  nodes: [...path.nodes].reverse().map((node) => ({
    ...node,
    handleIn: node.handleOut,
    handleOut: node.handleIn,
    handleInBehavior: node.handleOutBehavior,
    handleOutBehavior: node.handleInBehavior
  }))
});
