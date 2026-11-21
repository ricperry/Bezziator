import type {
  AxisConstraint,
  ControlElementRef,
  BezziatorDocument,
  PivotMode,
  ProportionalSettings,
  SelectionState,
  TransformKind,
  Vec2
} from "./types";
import { cloneDocument, findPath, nextNode, nodeIndex } from "./document";
import { applyPairConstraint, handleEndpoint, setHandleBehavior, setHandleVector } from "./handles";
import { falloffWeight, geometricAnchorDistances } from "./proportional";
import { parseRefKey } from "./refs";
import { controlPointForRef, selectedControlPoints, selectionBoundsCenter, selectionMedian } from "./selection";
import { cubicForSegment, splitCubic, type CubicPoints } from "./subdivision";
import { add, distance, dot, fromAngle, length, normalize, rotateAround, scale, scaleAround, subtract, vec } from "./vec";

export type MoveConstraint = "free" | "handle-angle" | "handle-length" | "node-curve-slide" | "node-normal";

export type TransformRequest = {
  kind: TransformKind;
  delta?: Vec2;
  scaleFactor?: number;
  angleRadians?: number;
  axis?: AxisConstraint;
  pivotMode: PivotMode;
  cursor: Vec2;
  proportional?: ProportionalSettings;
  preserveHandleAngle?: boolean;
  moveConstraint?: MoveConstraint;
};

export type TransformWarning = {
  kind: "node-constraint-conversion";
  from: "smooth" | "symmetrical";
  to: "free";
  count: number;
};

export type TransformResult = {
  document: BezziatorDocument;
  warnings: TransformWarning[];
};

type CapturedControl =
  | { kind: "anchor"; pathId: string; nodeId: string; point: Vec2; origin: Vec2 }
  | {
      kind: "handle-in";
      pathId: string;
      nodeId: string;
      point: Vec2;
      origin: Vec2;
      selectedDirectly: boolean;
    }
  | {
      kind: "handle-out";
      pathId: string;
      nodeId: string;
      point: Vec2;
      origin: Vec2;
      selectedDirectly: boolean;
    };

export const applyTransform = (
  document: BezziatorDocument,
  selection: SelectionState,
  request: TransformRequest
): BezziatorDocument => applyTransformWithWarnings(document, selection, request).document;

export const applyTransformWithWarnings = (
  document: BezziatorDocument,
  selection: SelectionState,
  request: TransformRequest
): TransformResult => {
  if (request.kind === "move" && request.moveConstraint === "node-curve-slide") {
    return {
      document: applyCurveSlideMove(document, selection, constrainedDelta(request)),
      warnings: []
    };
  }
  const controls = captureSelectedControls(document, selection);
  if (controls.length === 0) {
    return { document: cloneDocument(document), warnings: [] };
  }
  const pivot = resolvePivot(document, selection, request.pivotMode, request.cursor);
  const anchorResults = new Map<string, Vec2>();
  const handleResults = new Map<string, { endpoint: Vec2; selectedDirectly: boolean }>();
  const transformedHandleNodeKeys = new Set<string>();
  controls.forEach((control) => {
    const controlPivot = request.pivotMode === "individual-origins" ? control.origin : pivot;
    const transformed = constrainHandleMove(
      control,
      constrainHandleAngle(control, transformControlPoint(document, control, controlPivot, request), request),
      request
    );
    const key = `${control.pathId}:${control.nodeId}`;
    if (control.kind === "anchor") {
      anchorResults.set(key, transformed);
    } else {
      handleResults.set(`${control.kind}:${key}`, {
        endpoint: transformed,
        selectedDirectly: control.selectedDirectly
      });
      transformedHandleNodeKeys.add(key);
    }
  });
  const updated = cloneDocument(document);
  const warningsByConstraint = new Map<"smooth" | "symmetrical", number>();
  updated.paths.forEach((path) => {
    const sourcePath = findPath(document, path.id) ?? path;
    const selectedAnchorIds = new Set(
      controls.filter((control) => control.pathId === path.id && control.kind === "anchor").map((control) => control.nodeId)
    );
    path.nodes.forEach((node) => {
      const anchorKey = `${path.id}:${node.id}`;
      const nextPosition = anchorResults.get(anchorKey);
      if (nextPosition) {
        node.position = nextPosition;
      }
    });
    if (request.kind === "move" && request.proportional?.enabled && selectedAnchorIds.size > 0) {
      const distances = geometricAnchorDistances(sourcePath, selectedAnchorIds);
      path.nodes.forEach((node) => {
        if (selectedAnchorIds.has(node.id)) {
          return;
        }
        const influence = falloffWeight(
          request.proportional!.falloff,
          distances.get(node.id) ?? Number.POSITIVE_INFINITY,
          request.proportional!.radius
        );
        if (influence > 0) {
          node.position = add(node.position, scale(constrainedDelta(request), influence));
        }
      });
    }
    path.nodes.forEach((node) => {
      const anchorKey = `${path.id}:${node.id}`;
      const originalConstraint = node.pairConstraint;
      const inEndpoint = handleResults.get(`handle-in:${anchorKey}`);
      const outEndpoint = handleResults.get(`handle-out:${anchorKey}`);
      if (inEndpoint) {
        if (inEndpoint.selectedDirectly) {
          setHandleBehavior(node, "in", "free");
        }
        setHandleVector(node, "in", subtract(inEndpoint.endpoint, node.position));
      }
      if (outEndpoint) {
        if (outEndpoint.selectedDirectly) {
          setHandleBehavior(node, "out", "free");
        }
        setHandleVector(node, "out", subtract(outEndpoint.endpoint, node.position));
      }
      if (inEndpoint && !outEndpoint) {
        applyPairConstraint(node, "in");
      }
      if (outEndpoint && !inEndpoint) {
        applyPairConstraint(node, "out");
      }
      if (
        transformedHandleNodeKeys.has(anchorKey) &&
        (originalConstraint === "smooth" || originalConstraint === "symmetrical") &&
        !handlesSatisfyConstraint(node.handleIn, node.handleOut, originalConstraint)
      ) {
        node.pairConstraint = "independent";
        warningsByConstraint.set(originalConstraint, (warningsByConstraint.get(originalConstraint) ?? 0) + 1);
      }
    });
  });
  return {
    document: updated,
    warnings: [...warningsByConstraint].map(([from, count]) => ({
      kind: "node-constraint-conversion",
      from,
      to: "free",
      count
    }))
  };
};

export const captureSelectedControls = (
  document: BezziatorDocument,
  selection: SelectionState
): CapturedControl[] => {
  const byKey = new Map<string, CapturedControl>();
  const refs = [...selection.selected].flatMap((key) => {
    const ref = parseRefKey(key);
    return ref ? [ref] : [];
  });
  const anchorOnlySelection = refs.length > 0 && refs.every((ref) => ref.kind === "anchor");
  [...selection.selected].forEach((key) => {
    const ref = parseRefKey(key);
    if (!ref) {
      return;
    }
    expandRef(document, ref, anchorOnlySelection).forEach((control) => {
      byKey.set(`${control.kind}:${control.pathId}:${control.nodeId}`, control);
    });
  });
  return [...byKey.values()];
};

const expandRef = (
  document: BezziatorDocument,
  ref: ControlElementRef,
  includeHandlesForAnchor: boolean
): CapturedControl[] => {
  const path = findPath(document, ref.pathId);
  if (!path) {
    return [];
  }
  if (ref.kind === "path") {
    return path.nodes.flatMap((node) => [
      { kind: "anchor", pathId: path.id, nodeId: node.id, point: node.position, origin: node.position },
      {
        kind: "handle-in",
        pathId: path.id,
        nodeId: node.id,
        point: handleEndpoint(node, "in"),
        origin: node.position,
        selectedDirectly: false
      },
      {
        kind: "handle-out",
        pathId: path.id,
        nodeId: node.id,
        point: handleEndpoint(node, "out"),
        origin: node.position,
        selectedDirectly: false
      }
    ]);
  }
  if (ref.kind === "segment") {
    const start = path.nodes.find((node) => node.id === ref.startNodeId);
    const next = start ? nextNode(path, nodeIndex(path, start.id)) : null;
    const controls: CapturedControl[] = [];
    if (start) {
      controls.push(
        { kind: "anchor", pathId: path.id, nodeId: start.id, point: start.position, origin: start.position },
        {
          kind: "handle-out",
          pathId: path.id,
          nodeId: start.id,
          point: handleEndpoint(start, "out"),
          origin: start.position,
          selectedDirectly: false
        }
      );
    }
    if (next) {
      controls.push(
        { kind: "anchor", pathId: path.id, nodeId: next.id, point: next.position, origin: next.position },
        {
          kind: "handle-in",
          pathId: path.id,
          nodeId: next.id,
          point: handleEndpoint(next, "in"),
          origin: next.position,
          selectedDirectly: false
        }
      );
    }
    return controls;
  }
  const node = path.nodes.find((candidate) => candidate.id === ref.nodeId);
  if (!node) {
    return [];
  }
  if (ref.kind === "anchor") {
    const controls: CapturedControl[] = [
      { kind: "anchor", pathId: path.id, nodeId: node.id, point: node.position, origin: node.position }
    ];
    if (includeHandlesForAnchor) {
      controls.push(
        {
          kind: "handle-in",
          pathId: path.id,
          nodeId: node.id,
          point: handleEndpoint(node, "in"),
          origin: node.position,
          selectedDirectly: false
        },
        {
          kind: "handle-out",
          pathId: path.id,
          nodeId: node.id,
          point: handleEndpoint(node, "out"),
          origin: node.position,
          selectedDirectly: false
        }
      );
    }
    return controls;
  }
  const side = ref.kind === "handle-in" ? "in" : "out";
  return [
    {
      kind: ref.kind,
      pathId: path.id,
      nodeId: node.id,
      point: handleEndpoint(node, side),
      origin: node.position,
      selectedDirectly: true
    }
  ];
};

export const resolveTransformPivot = (
  document: BezziatorDocument,
  selection: SelectionState,
  pivotMode: PivotMode,
  cursor: Vec2
): Vec2 => {
  if (pivotMode === "2d-cursor") {
    return cursor;
  }
  if (pivotMode === "page-center") {
    return vec(document.page.width / 2, document.page.height / 2);
  }
  if (pivotMode === "active-element" && selection.active) {
    return controlPointForRef(document, selection.active) ?? vec();
  }
  if (pivotMode === "bounding-box-center") {
    return selectionBoundsCenter(document, selection);
  }
  const points = selectedControlPoints(document, selection);
  return points.length > 0 ? selectionMedian(document, selection) : vec();
};

const resolvePivot = resolveTransformPivot;

const transformPoint = (point: Vec2, pivot: Vec2, request: TransformRequest): Vec2 => {
  if (request.kind === "move") {
    return add(point, constrainedDelta(request));
  }
  if (request.kind === "scale") {
    const factor = request.scaleFactor ?? 1;
    const axisFactor = request.axis === "x" ? vec(factor, 1) : request.axis === "y" ? vec(1, factor) : vec(factor, factor);
    return scaleAround(point, pivot, axisFactor);
  }
  if (request.kind === "rotate") {
    return rotateAround(point, pivot, request.angleRadians ?? 0);
  }
  return point;
};

const transformControlPoint = (
  document: BezziatorDocument,
  control: CapturedControl,
  pivot: Vec2,
  request: TransformRequest
): Vec2 => {
  if (request.kind !== "move" || request.moveConstraint !== "node-normal") {
    return transformPoint(control.point, pivot, request);
  }
  const normal = localNodeNormal(document, control.pathId, control.nodeId);
  const delta = request.delta ?? vec();
  const constrained = scale(normal, dot(delta, normal));
  return add(control.point, constrained);
};

const constrainHandleAngle = (
  control: CapturedControl,
  transformed: Vec2,
  request: TransformRequest
): Vec2 => {
  if (!request.preserveHandleAngle || control.kind === "anchor") {
    return transformed;
  }
  const originalVector = subtract(control.point, control.origin);
  const originalLength = length(originalVector);
  if (originalLength === 0) {
    return transformed;
  }
  const direction = scale(originalVector, 1 / originalLength);
  const transformedVector = subtract(transformed, control.origin);
  const projectedLength = Math.max(0, dot(transformedVector, direction));
  return add(control.origin, scale(direction, projectedLength));
};

const constrainHandleMove = (
  control: CapturedControl,
  transformed: Vec2,
  request: TransformRequest
): Vec2 => {
  if (request.kind !== "move" || (control.kind !== "handle-in" && control.kind !== "handle-out")) {
    return transformed;
  }
  const originalVector = subtract(control.point, control.origin);
  const originalLength = length(originalVector);
  const transformedVector = subtract(transformed, control.origin);
  if (request.moveConstraint === "handle-angle") {
    if (originalLength === 0) {
      return transformed;
    }
    const direction = scale(originalVector, 1 / originalLength);
    return add(control.origin, scale(direction, dot(transformedVector, direction)));
  }
  if (request.moveConstraint === "handle-length") {
    const transformedLength = length(transformedVector);
    if (originalLength === 0 || transformedLength === 0) {
      return transformed;
    }
    return add(control.origin, scale(transformedVector, originalLength / transformedLength));
  }
  return transformed;
};

const constrainedDelta = (request: TransformRequest): Vec2 => {
  const delta = request.delta ?? vec();
  if (request.axis === "x") {
    return vec(delta.x, 0);
  }
  if (request.axis === "y") {
    return vec(0, delta.y);
  }
  return delta;
};

const applyCurveSlideMove = (
  document: BezziatorDocument,
  selection: SelectionState,
  delta: Vec2
): BezziatorDocument => {
  const anchorRefs = selectedAnchorRefs(selection);
  if (anchorRefs.length === 0) {
    return cloneDocument(document);
  }
  const updated = cloneDocument(document);
  anchorRefs.forEach((ref) => {
    const sourcePath = findPath(document, ref.pathId);
    const targetPath = findPath(updated, ref.pathId);
    if (!sourcePath || !targetPath) {
      return;
    }
    const slide = curveSlideForNode(sourcePath, ref.nodeId, delta);
    if (!slide) {
      return;
    }
    applySlideResult(targetPath, slide);
  });
  return updated;
};

const selectedAnchorRefs = (selection: SelectionState): Array<Extract<ControlElementRef, { kind: "anchor" }>> =>
  [...selection.selected].flatMap((key) => {
    const ref = parseRefKey(key);
    return ref?.kind === "anchor" ? [ref] : [];
  });

type CurveSlideResult = {
  nodeId: string;
  position: Vec2;
  handleIn: Vec2;
  handleOut: Vec2;
  leadingSide: "in" | "out" | null;
  neighborHandles: Array<{ nodeId: string; side: "in" | "out"; handle: Vec2 }>;
};

const curveSlideForNode = (
  path: BezziatorDocument["paths"][number],
  nodeId: string,
  delta: Vec2
): CurveSlideResult | null => {
  const index = nodeIndex(path, nodeId);
  const node = path.nodes[index];
  if (!node) {
    return null;
  }
  const tangent = localNodeTangent(path, node.id);
  const signedDistance = dot(delta, tangent);
  if (signedDistance === 0) {
    return {
      nodeId: node.id,
      position: node.position,
      handleIn: node.handleIn,
      handleOut: node.handleOut,
      leadingSide: null,
      neighborHandles: []
    };
  }
  const previousIndex = index > 0 ? index - 1 : path.closed ? path.nodes.length - 1 : -1;
  const previous = path.nodes[previousIndex];
  if (signedDistance > 0) {
    const next = nextNode(path, index);
    if (!next) {
      const position = add(node.position, scale(tangent, signedDistance));
      const trailing = previous ? fitForwardTrailingSegment(path, previousIndex, null, position) : null;
      return {
        nodeId: node.id,
        position,
        handleIn: trailing?.handleIn ?? node.handleIn,
        handleOut: node.handleOut,
        leadingSide: null,
        neighborHandles: trailing ? [trailing.neighborHandle] : []
      };
    }
    const cubic = cubicForSegment(path, index);
    const t = slideTForDistance(cubic, Math.max(0, signedDistance));
    const split = splitCubic(cubic, t);
    const trailing = previous ? fitForwardTrailingSegment(path, previousIndex, split.left, split.left.p3) : null;
    return {
      nodeId: node.id,
      position: split.left.p3,
      handleIn: trailing?.handleIn ?? node.handleIn,
      handleOut: subtract(split.right.p1, split.right.p0),
      leadingSide: "out",
      neighborHandles: [
        ...(trailing ? [trailing.neighborHandle] : []),
        { nodeId: next.id, side: "in", handle: subtract(split.right.p2, next.position) }
      ]
    };
  }
  if (!previous) {
    const position = add(node.position, scale(tangent, signedDistance));
    const trailing = nextNode(path, index)
      ? fitBackwardTrailingSegment(path, index, null, position)
      : null;
    return {
      nodeId: node.id,
      position,
      handleIn: node.handleIn,
      handleOut: trailing?.handleOut ?? node.handleOut,
      leadingSide: null,
      neighborHandles: trailing ? [trailing.neighborHandle] : []
    };
  }
  const cubic = cubicForSegment(path, previousIndex);
  const t = 1 - slideTForDistance(reverseCubic(cubic), Math.max(0, -signedDistance));
  const split = splitCubic(cubic, t);
  const trailing = nextNode(path, index)
    ? fitBackwardTrailingSegment(path, index, split.right, split.left.p3)
    : null;
  return {
    nodeId: node.id,
    position: split.left.p3,
    handleIn: subtract(split.left.p2, split.left.p3),
    handleOut: trailing?.handleOut ?? node.handleOut,
    leadingSide: "in",
    neighborHandles: [
      { nodeId: previous.id, side: "out", handle: subtract(split.left.p1, previous.position) },
      ...(trailing ? [trailing.neighborHandle] : [])
    ]
  };
};

const fitForwardTrailingSegment = (
  path: BezziatorDocument["paths"][number],
  previousIndex: number,
  consumedLeading: CubicPoints | null,
  position: Vec2
): { handleIn: Vec2; neighborHandle: { nodeId: string; side: "out"; handle: Vec2 } } | null => {
  const previous = path.nodes[previousIndex];
  if (!previous) {
    return null;
  }
  const previousCubic = cubicForSegment(path, previousIndex);
  const fit = fitCubicToComposite(
    previousCubic.p0,
    position,
    cubicDerivative(previousCubic, 0),
    consumedLeading ? cubicDerivative(consumedLeading, 1) : cubicDerivative(previousCubic, 1),
    consumedLeading ? [previousCubic, consumedLeading] : [previousCubic]
  );
  const blend = consumedLeading ? consumedArcBlend(previousCubic, consumedLeading) : 1;
  const originalHandleIn = subtract(previousCubic.p2, previousCubic.p3);
  const originalNeighborHandle = subtract(previousCubic.p1, previousCubic.p0);
  return {
    handleIn: lerpVec(originalHandleIn, fit.handleIn, blend),
    neighborHandle: { nodeId: previous.id, side: "out", handle: lerpVec(originalNeighborHandle, fit.handleOut, blend) }
  };
};

const fitBackwardTrailingSegment = (
  path: BezziatorDocument["paths"][number],
  index: number,
  consumedPrevious: CubicPoints | null,
  position: Vec2
): { handleOut: Vec2; neighborHandle: { nodeId: string; side: "in"; handle: Vec2 } } | null => {
  const next = nextNode(path, index);
  if (!next) {
    return null;
  }
  const nextCubic = cubicForSegment(path, index);
  const fit = fitCubicToComposite(
    position,
    nextCubic.p3,
    consumedPrevious ? cubicDerivative(consumedPrevious, 0) : cubicDerivative(nextCubic, 0),
    cubicDerivative(nextCubic, 1),
    consumedPrevious ? [consumedPrevious, nextCubic] : [nextCubic]
  );
  const blend = consumedPrevious ? consumedArcBlend(nextCubic, consumedPrevious) : 1;
  const originalHandleOut = subtract(nextCubic.p1, nextCubic.p0);
  const originalNeighborHandle = subtract(nextCubic.p2, nextCubic.p3);
  return {
    handleOut: lerpVec(originalHandleOut, fit.handleOut, blend),
    neighborHandle: { nodeId: next.id, side: "in", handle: lerpVec(originalNeighborHandle, fit.handleIn, blend) }
  };
};

const applySlideResult = (path: BezziatorDocument["paths"][number], slide: CurveSlideResult): void => {
  const node = path.nodes.find((candidate) => candidate.id === slide.nodeId);
  if (!node) {
    return;
  }
  node.position = slide.position;
  node.handleIn = slide.handleIn;
  node.handleOut = slide.handleOut;
  applySlidePairConstraint(node, slide.leadingSide);
  slide.neighborHandles.forEach((neighborHandle) => {
    const neighbor = path.nodes.find((candidate) => candidate.id === neighborHandle.nodeId);
    if (neighbor) {
      setHandleVector(neighbor, neighborHandle.side, neighborHandle.handle);
    }
  });
};

const applySlidePairConstraint = (
  node: BezziatorDocument["paths"][number]["nodes"][number],
  leadingSide: "in" | "out" | null
): void => {
  if (!leadingSide || node.pairConstraint === "independent") {
    return;
  }
  const leading = leadingSide === "in" ? node.handleIn : node.handleOut;
  const trailingSide = leadingSide === "in" ? "out" : "in";
  const trailing = trailingSide === "in" ? node.handleIn : node.handleOut;
  if (length(leading) === 0) {
    return;
  }
  const constrained =
    node.pairConstraint === "symmetrical"
      ? scale(leading, -1)
      : fromAngle(Math.atan2(leading.y, leading.x) + Math.PI, length(trailing));
  if (trailingSide === "in") {
    node.handleIn = constrained;
  } else {
    node.handleOut = constrained;
  }
};

const slideTForDistance = (cubic: CubicPoints, signedDistance: number): number => {
  const total = cubicLength(cubic);
  if (total === 0) {
    return 0;
  }
  return Math.max(0, Math.min(1, signedDistance / total));
};

const cubicLength = (cubic: CubicPoints): number => {
  let total = 0;
  let previous = cubic.p0;
  for (let step = 1; step <= 32; step += 1) {
    const current = cubicPoint(cubic, step / 32);
    total += length(subtract(current, previous));
    previous = current;
  }
  return total;
};

const cubicPoint = (cubic: CubicPoints, t: number): Vec2 => {
  const mt = 1 - t;
  return add(
    add(scale(cubic.p0, mt ** 3), scale(cubic.p1, 3 * mt ** 2 * t)),
    add(scale(cubic.p2, 3 * mt * t ** 2), scale(cubic.p3, t ** 3))
  );
};

const cubicDerivative = (cubic: CubicPoints, t: number): Vec2 => {
  const mt = 1 - t;
  return add(
    add(scale(subtract(cubic.p1, cubic.p0), 3 * mt * mt), scale(subtract(cubic.p2, cubic.p1), 6 * mt * t)),
    scale(subtract(cubic.p3, cubic.p2), 3 * t * t)
  );
};

const fitCubicToComposite = (
  start: Vec2,
  end: Vec2,
  startDerivative: Vec2,
  endDerivative: Vec2,
  pieces: CubicPoints[]
): { handleOut: Vec2; handleIn: Vec2 } => {
  const chord = subtract(end, start);
  const fallbackDirection = length(chord) === 0 ? vec(1, 0) : normalize(chord);
  const startDirection = length(startDerivative) === 0 ? fallbackDirection : normalize(startDerivative);
  const endDirection = length(endDerivative) === 0 ? fallbackDirection : normalize(endDerivative);
  const samples = compositeSamples(pieces, 24);
  let c00 = 0;
  let c01 = 0;
  let c11 = 0;
  let x0 = 0;
  let x1 = 0;
  samples.slice(1, -1).forEach((sample) => {
    const t = sample.t;
    const mt = 1 - t;
    const b0 = mt ** 3;
    const b1 = 3 * mt * mt * t;
    const b2 = 3 * mt * t * t;
    const b3 = t ** 3;
    const base = add(scale(start, b0 + b1), scale(end, b2 + b3));
    const a = scale(startDirection, b1);
    const b = scale(endDirection, -b2);
    const rhs = subtract(sample.point, base);
    c00 += dot(a, a);
    c01 += dot(a, b);
    c11 += dot(b, b);
    x0 += dot(a, rhs);
    x1 += dot(b, rhs);
  });
  const determinant = c00 * c11 - c01 * c01;
  const fallbackLength = length(chord) / 3;
  if (Math.abs(determinant) < 1e-9) {
    return {
      handleOut: scale(startDirection, fallbackLength),
      handleIn: scale(endDirection, -fallbackLength)
    };
  }
  const alpha = Math.max(0, (x0 * c11 - x1 * c01) / determinant);
  const beta = Math.max(0, (c00 * x1 - c01 * x0) / determinant);
  return {
    handleOut: scale(startDirection, alpha),
    handleIn: scale(endDirection, -beta)
  };
};

const consumedArcBlend = (base: CubicPoints, consumed: CubicPoints): number => {
  const baseLength = cubicLength(base);
  const consumedLength = cubicLength(consumed);
  if (baseLength === 0 || consumedLength === 0) {
    return 0;
  }
  return smoothstep(Math.min(1, consumedLength / (baseLength * 0.2)));
};

const smoothstep = (value: number): number => value * value * (3 - 2 * value);

const lerpVec = (a: Vec2, b: Vec2, t: number): Vec2 =>
  add(a, scale(subtract(b, a), t));

const compositeSamples = (pieces: CubicPoints[], count: number): Array<{ point: Vec2; t: number }> => {
  const polyline: Vec2[] = [];
  pieces.forEach((piece, pieceIndex) => {
    for (let step = 0; step <= 16; step += 1) {
      if (pieceIndex > 0 && step === 0) {
        continue;
      }
      polyline.push(cubicPoint(piece, step / 16));
    }
  });
  if (polyline.length === 0) {
    return [];
  }
  const cumulative = [0];
  for (let index = 1; index < polyline.length; index += 1) {
    cumulative.push(cumulative[index - 1]! + distance(polyline[index - 1]!, polyline[index]!));
  }
  const total = cumulative.at(-1)!;
  if (total === 0) {
    return polyline.map((point) => ({ point, t: 0 }));
  }
  return Array.from({ length: count + 1 }, (_, sampleIndex) => {
    const target = (total * sampleIndex) / count;
    const segmentIndex = Math.min(
      cumulative.findIndex((value) => value >= target),
      cumulative.length - 1
    );
    if (segmentIndex <= 0) {
      return { point: polyline[0]!, t: 0 };
    }
    const previousLength = cumulative[segmentIndex - 1]!;
    const nextLength = cumulative[segmentIndex]!;
    const localT = nextLength === previousLength ? 0 : (target - previousLength) / (nextLength - previousLength);
    return {
      point: add(polyline[segmentIndex - 1]!, scale(subtract(polyline[segmentIndex]!, polyline[segmentIndex - 1]!), localT)),
      t: target / total
    };
  });
};

const reverseCubic = (cubic: CubicPoints): CubicPoints => ({
  p0: cubic.p3,
  p1: cubic.p2,
  p2: cubic.p1,
  p3: cubic.p0
});

const localNodeNormal = (document: BezziatorDocument, pathId: string, nodeId: string): Vec2 => {
  const path = findPath(document, pathId);
  return path ? rotateQuarter(localNodeTangent(path, nodeId)) : vec(0, 1);
};

const localNodeTangent = (path: BezziatorDocument["paths"][number], nodeId: string): Vec2 => {
  const index = nodeIndex(path, nodeId);
  const node = path.nodes[index];
  if (!node) {
    return vec(1, 0);
  }
  const previous = index > 0 ? path.nodes[index - 1] : path.closed ? path.nodes.at(-1) : undefined;
  const next = path.nodes[index + 1] ?? (path.closed ? path.nodes[0] : undefined);
  const incoming = tangentIntoNode(node, previous);
  const outgoing = tangentOutOfNode(node, next);
  if (incoming && outgoing) {
    const sum = add(incoming, outgoing);
    if (length(sum) > 1e-6) {
      return normalize(sum);
    }
    return outgoing;
  }
  return outgoing ?? incoming ?? vec(1, 0);
};

const tangentIntoNode = (node: BezziatorDocument["paths"][number]["nodes"][number], previous?: BezziatorDocument["paths"][number]["nodes"][number]): Vec2 | null => {
  if (length(node.handleIn) > 1e-6) {
    return normalize(scale(node.handleIn, -1));
  }
  return previous ? normalize(subtract(node.position, previous.position)) : null;
};

const tangentOutOfNode = (node: BezziatorDocument["paths"][number]["nodes"][number], next?: BezziatorDocument["paths"][number]["nodes"][number]): Vec2 | null => {
  if (length(node.handleOut) > 1e-6) {
    return normalize(node.handleOut);
  }
  return next ? normalize(subtract(next.position, node.position)) : null;
};

const rotateQuarter = (value: Vec2): Vec2 => vec(-value.y, value.x);

const handlesSatisfyConstraint = (
  handleIn: Vec2,
  handleOut: Vec2,
  constraint: "smooth" | "symmetrical"
): boolean => {
  const inLength = length(handleIn);
  const outLength = length(handleOut);
  if (inLength === 0 || outLength === 0) {
    return true;
  }
  const cross = handleIn.x * handleOut.y - handleIn.y * handleOut.x;
  const collinear = Math.abs(cross) <= 1e-6 * inLength * outLength;
  const oppositeDirections = dot(handleIn, handleOut) <= 0;
  if (!collinear || !oppositeDirections) {
    return false;
  }
  if (constraint === "symmetrical") {
    return Math.abs(inLength - outLength) <= 1e-6 * Math.max(inLength, outLength);
  }
  return true;
};
