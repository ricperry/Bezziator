import { describe, expect, it } from "vitest";
import { createHistory, pushHistory } from "./history";
import { makeTestDocument } from "./testUtils";
import { vec } from "./vec";
import { deserializeWorkingDocument, serializeWorkingDocument } from "./workingDocument";

describe("Bezziator working document format", () => {
  it("round-trips document data and unlimited undo/redo stacks", () => {
    const initial = makeTestDocument();
    const afterOpacity = {
      ...initial,
      referenceImage: {
        ...initial.referenceImage,
        opacity: 0.25,
        position: vec(32, 48),
        scale: 1.75,
        rotation: Math.PI / 6
      }
    };
    const afterPathChange = {
      ...afterOpacity,
      paths: [
        {
          ...afterOpacity.paths[0]!,
          nodes: [
            { ...afterOpacity.paths[0]!.nodes[0]!, handleOut: vec(42, -12) },
            ...afterOpacity.paths[0]!.nodes.slice(1)
          ]
        }
      ]
    };
    const undoneDocument = {
      ...afterOpacity,
      referenceImage: { ...afterOpacity.referenceImage, visible: false }
    };
    const history = {
      ...pushHistory(pushHistory(createHistory(), "Reference transform", initial, afterOpacity), "Handle edit", afterOpacity, afterPathChange),
      redoStack: [{ label: "Redo reference visibility", before: afterOpacity, after: undoneDocument }]
    };

    const restored = deserializeWorkingDocument(serializeWorkingDocument(afterPathChange, history));

    expect(restored.document).toEqual(afterPathChange);
    expect(restored.history.undoStack).toHaveLength(2);
    expect(restored.history.redoStack).toHaveLength(1);
    expect(restored.history.undoStack[0]!.before.referenceImage.dataUrl).toBe("data:image/png;base64,abc");
    expect(restored.history.undoStack[1]!.after.paths[0]!.nodes[0]!.handleOut).toEqual(vec(42, -12));
    expect(restored.history.redoStack[0]!.after.referenceImage.visible).toBe(false);
  });

  it("rejects non-Bezziator files", () => {
    expect(() => deserializeWorkingDocument(JSON.stringify({ format: "svg" }))).toThrow(
      "File is not a Bezziator working document"
    );
  });
});
