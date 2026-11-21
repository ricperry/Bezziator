import type { EditablePath, ProportionalFalloff } from "./types";
import { distance } from "./vec";

export const falloffWeight = (falloff: ProportionalFalloff, distanceValue: number, radius: number): number => {
  if (radius <= 0 || distanceValue > radius) {
    return 0;
  }
  const t = Math.max(0, Math.min(1, distanceValue / radius));
  if (falloff === "constant") {
    return 1;
  }
  if (falloff === "linear") {
    return 1 - t;
  }
  return 3 * (1 - t) ** 2 - 2 * (1 - t) ** 3;
};

export const geometricAnchorDistances = (path: EditablePath, selectedNodeIds: Set<string>): Map<string, number> => {
  const distances = new Map<string, number>();
  const selectedPositions = path.nodes
    .filter((node) => selectedNodeIds.has(node.id))
    .map((node) => node.position);
  path.nodes.forEach((node) => {
    if (selectedNodeIds.has(node.id)) {
      distances.set(node.id, 0);
      return;
    }
    distances.set(
      node.id,
      selectedPositions.reduce(
        (best, position) => Math.min(best, distance(node.position, position)),
        Number.POSITIVE_INFINITY
      )
    );
  });
  return distances;
};
