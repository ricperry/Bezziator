import { describe, expect, it } from "vitest";
import { createPrimitivePath } from "./document";
import { length, vec } from "./vec";

describe("primitive path creation", () => {
  it("creates a line primitive", () => {
    const path = createPrimitivePath("line");
    expect(path.closed).toBe(false);
    expect(path.nodes).toHaveLength(2);
    expect(path.nodes[0]!.position).toEqual(vec(392, 384));
    expect(path.nodes[1]!.position).toEqual(vec(632, 384));
  });

  it("creates polygon primitives with vector handles", () => {
    const triangle = createPrimitivePath("triangle");
    const square = createPrimitivePath("square");
    expect(triangle.closed).toBe(true);
    expect(triangle.nodes).toHaveLength(3);
    expect(square.closed).toBe(true);
    expect(square.nodes).toHaveLength(4);
    expect(square.nodes.every((node) => node.handleInBehavior === "vector" && node.handleOutBehavior === "vector")).toBe(true);
  });

  it("creates a circle primitive with cubic smooth handles", () => {
    const path = createPrimitivePath("circle");
    expect(path.closed).toBe(true);
    expect(path.nodes).toHaveLength(4);
    expect(path.nodes.every((node) => node.pairConstraint === "smooth")).toBe(true);
    expect(path.nodes.every((node) => length(node.handleIn) > 0 && length(node.handleOut) > 0)).toBe(true);
  });
});
