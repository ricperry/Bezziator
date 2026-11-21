import type { ControlElementRef, BezziatorDocument, SelectionState, Vec2 } from "./types";
import { refKey } from "./refs";
import { add, distance, scale } from "./vec";

export type HitTarget = {
  ref: ControlElementRef;
  distance: number;
  t?: number;
};

export type ControlHitTestOptions = {
  selection?: SelectionState;
  includeRef?: RefPredicate;
  cycleFromActive?: boolean;
};

type ControlHitCandidate = HitTarget & {
  point: Vec2;
};

type RefPredicate = (ref: ControlElementRef) => boolean;

export const editableControlPoints = (
  document: BezziatorDocument,
  includeRef: RefPredicate = () => true
): Array<{ ref: ControlElementRef; point: Vec2 }> =>
  document.paths.flatMap((path) =>
    path.nodes.flatMap((node) => {
      const refs = [
        { ref: { kind: "anchor", pathId: path.id, nodeId: node.id } satisfies ControlElementRef, point: node.position },
        {
          ref: { kind: "handle-in", pathId: path.id, nodeId: node.id } satisfies ControlElementRef,
          point: add(node.position, node.handleIn)
        },
        {
          ref: { kind: "handle-out", pathId: path.id, nodeId: node.id } satisfies ControlElementRef,
          point: add(node.position, node.handleOut)
        }
      ];
      return refs.filter(({ ref }) => includeRef(ref));
    })
  );

export const hitTestControls = (
  document: BezziatorDocument,
  point: Vec2,
  tolerance: number,
  options: ControlHitTestOptions = {}
): HitTarget | null => {
  const candidates = editableControlPoints(document, options.includeRef)
    .map(({ ref, point: controlPoint }) => ({ ref, point: controlPoint, distance: distance(controlPoint, point) }))
    .filter((candidate) => candidate.distance <= tolerance)
    .sort(compareControlHits);
  const cycledHit = options.selection && options.cycleFromActive ? cycleHit(candidates, options.selection) : null;
  if (cycledHit) {
    return cycledHit;
  }
  return candidates[0] ?? null;
};

export const hitTestPathOrSegment = (
  document: BezziatorDocument,
  point: Vec2,
  tolerance: number,
  objectMode: boolean,
  includeRef: RefPredicate = () => true
): HitTarget | null => {
  const candidates: HitTarget[] = [];
  document.paths.forEach((path) => {
    const segmentCount = path.closed ? path.nodes.length : path.nodes.length - 1;
    for (let index = 0; index < segmentCount; index += 1) {
      const start = path.nodes[index]!;
      const end = path.nodes[index + 1] ?? path.nodes[0]!;
      const hit = distanceToCubic(
        point,
        start.position,
        add(start.position, start.handleOut),
        add(end.position, end.handleIn),
        end.position
      );
      const ref: ControlElementRef = objectMode
        ? { kind: "path", pathId: path.id }
        : { kind: "segment", pathId: path.id, startNodeId: start.id };
      if (hit.distance <= tolerance && includeRef(ref)) {
        candidates.push({ ref, distance: hit.distance, t: hit.t });
      }
    }
  });
  return candidates.sort((a, b) => a.distance - b.distance)[0] ?? null;
};

const compareControlHits = (a: ControlHitCandidate, b: ControlHitCandidate): number =>
  controlPriority(a.ref) - controlPriority(b.ref) || a.distance - b.distance || refKey(a.ref).localeCompare(refKey(b.ref));

const controlPriority = (ref: ControlElementRef): number => {
  switch (ref.kind) {
    case "anchor":
      return 0;
    case "handle-in":
      return 1;
    case "handle-out":
      return 2;
    case "segment":
      return 3;
    case "path":
      return 4;
  }
};

const cycleHit = (
  candidates: ControlHitCandidate[],
  selection: SelectionState
): HitTarget | null => {
  if (!candidates.some((candidate) => candidate.ref.kind === "anchor")) {
    return null;
  }
  const activeIndex = selection.active
    ? candidates.findIndex((candidate) => refKey(candidate.ref) === refKey(selection.active!))
    : -1;
  if (activeIndex < 0 || candidates.length <= 1) {
    return null;
  }
  return candidates[(activeIndex + 1) % candidates.length]!;
};

const distanceToCubic = (point: Vec2, p0: Vec2, p1: Vec2, p2: Vec2, p3: Vec2): { distance: number; t: number } => {
  let best = { distance: Number.POSITIVE_INFINITY, t: 0 };
  let previous = p0;
  for (let step = 1; step <= 32; step += 1) {
    const endT = step / 32;
    const startT = (step - 1) / 32;
    const current = cubicPoint(p0, p1, p2, p3, endT);
    const segmentHit = distanceToSegment(point, previous, current);
    if (segmentHit.distance < best.distance) {
      best = { distance: segmentHit.distance, t: startT + (endT - startT) * segmentHit.t };
    }
    previous = current;
  }
  return best;
};

const cubicPoint = (p0: Vec2, p1: Vec2, p2: Vec2, p3: Vec2, t: number): Vec2 => {
  const mt = 1 - t;
  return add(
    add(scale(p0, mt ** 3), scale(p1, 3 * mt ** 2 * t)),
    add(scale(p2, 3 * mt * t ** 2), scale(p3, t ** 3))
  );
};

const distanceToSegment = (point: Vec2, a: Vec2, b: Vec2): { distance: number; t: number } => {
  const ab = { x: b.x - a.x, y: b.y - a.y };
  const ap = { x: point.x - a.x, y: point.y - a.y };
  const lengthSq = ab.x ** 2 + ab.y ** 2;
  const t = lengthSq === 0 ? 0 : Math.max(0, Math.min(1, (ap.x * ab.x + ap.y * ab.y) / lengthSq));
  return { distance: distance(point, { x: a.x + ab.x * t, y: a.y + ab.y * t }), t };
};
