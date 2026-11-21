import { createNode, createPath } from "./document";
import type { BezziatorDocument } from "./types";
import { vec } from "./vec";

export const makeTestDocument = (): BezziatorDocument => {
  const a = createNode(vec(0, 0));
  const b = createNode(vec(90, 0));
  const c = createNode(vec(180, 60));
  a.id = "a";
  b.id = "b";
  c.id = "c";
  a.handleOut = vec(30, 0);
  b.handleIn = vec(-30, 0);
  b.handleOut = vec(30, 20);
  c.handleIn = vec(-30, -20);
  const path = createPath([a, b, c], false);
  path.id = "path";
  return {
    paths: [path],
    page: { width: 200, height: 120 },
    referenceImage: {
      dataUrl: "data:image/png;base64,abc",
      visible: true,
      locked: true,
      opacity: 0.5,
      position: vec(10, 10),
      scale: 1,
      rotation: 0
    }
  };
};
