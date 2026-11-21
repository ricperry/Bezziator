import { Copy, Download, FolderOpen, ImageOff, Minimize2, Plus, Save, Scissors } from "lucide-react";
import { useMemo, useRef, useState, type Dispatch } from "react";
import { applyAlignmentOperation, type AlignmentOperation } from "../core/alignment";
import { createPrimitivePath, type PrimitiveShape } from "../core/document";
import { matchHandleAngle, matchHandleLength, rotateHandlesBy, type HandleSide } from "../core/handles";
import { createHistory } from "../core/history";
import { patternedSelection, everyNthSelection } from "../core/patterns";
import { parseRefKey } from "../core/refs";
import { importSvgPathElement, exportPathData, exportPathElement, exportSvgDocument, pathsToDocument } from "../core/svg";
import { subdivideSelection } from "../core/subdivision";
import type { EditablePath, BezziatorDocument, PivotMode } from "../core/types";
import { selectionForEditableScope, type EditorAction, type EditorState } from "../editor/state";
import { readWorkingDocumentFile, WORKING_DOCUMENT_ACCEPT_EXTENSIONS } from "../editor/workingDocumentFile";

type Props = {
  state: EditorState;
  dispatch: Dispatch<EditorAction>;
  onSaveWorkingDocument: () => void;
};

const pivotOptions: Array<{ value: PivotMode; label: string }> = [
  { value: "selection-median", label: "Median" },
  { value: "bounding-box-center", label: "Bounds" },
  { value: "active-element", label: "Active" },
  { value: "individual-origins", label: "Individual" },
  { value: "page-center", label: "Page" },
  { value: "2d-cursor", label: "Cursor" }
];

const shapeOptions: Array<{ value: PrimitiveShape; label: string }> = [
  { value: "line", label: "Line" },
  { value: "triangle", label: "Triangle" },
  { value: "square", label: "Square" },
  { value: "circle", label: "Circle" }
];

const SVG_FILE_ACCEPT_EXTENSIONS = ".svg,image/svg+xml";
const OPEN_FILE_ACCEPT_EXTENSIONS = `${WORKING_DOCUMENT_ACCEPT_EXTENSIONS},${SVG_FILE_ACCEPT_EXTENSIONS}`;

export const SidePanel = ({ state, dispatch, onSaveWorkingDocument }: Props) => {
  const [importText, setImportText] = useState("");
  const [shapeMenuOpen, setShapeMenuOpen] = useState(false);
  const svgImportInputRef = useRef<HTMLInputElement | null>(null);
  const activePath = state.document.paths[0] ?? null;
  const pathData = useMemo(() => (activePath ? exportPathData(activePath) : ""), [activePath]);
  const hasReferenceImage = Boolean(state.document.referenceImage.dataUrl);

  return (
    <aside className="bz-side">
      <section>
        <h2>Document</h2>
        <button type="button" onClick={onSaveWorkingDocument}>
          <Save size={16} />
          Save
        </button>
        <label className="bz-file-button">
          <FolderOpen size={16} />
          Open
          <input
            type="file"
            accept={OPEN_FILE_ACCEPT_EXTENSIONS}
            onChange={(event) => {
              const file = event.target.files?.[0];
              event.currentTarget.value = "";
              if (!file) {
                return;
              }
              if (isSvgFile(file)) {
                openSvgFile(file, dispatch);
                return;
              }
              readWorkingDocumentFile(file)
                .then(({ document, history }) => {
                  dispatch({
                    type: "restore-working-document",
                    document,
                    history,
                    status: `Opened ${file.name}`
                  });
                })
                .catch((error: unknown) => {
                  dispatch({
                    type: "status",
                    status: error instanceof Error ? error.message : "Could not open Bezziator document"
                  });
                });
            }}
          />
        </label>
      </section>

      <section>
        <h2>Transform</h2>
        <label>
          Pivot
          <select
            value={state.pivotMode}
            onChange={(event) => dispatch({ type: "set-pivot", pivotMode: event.target.value as PivotMode })}
          >
            {pivotOptions.map((option) => (
              <option key={option.value} value={option.value}>
                {option.label}
              </option>
            ))}
          </select>
        </label>
        <label className="bz-check">
          <input
            type="checkbox"
            checked={state.proportional.enabled}
            onChange={(event) => dispatch({ type: "set-proportional", proportional: { enabled: event.target.checked } })}
          />
          Proportional move
        </label>
        <label>
          Radius
          <input
            type="range"
            min="24"
            max="600"
            value={state.proportional.radius}
            onChange={(event) =>
              dispatch({ type: "set-proportional", proportional: { radius: Number(event.target.value) } })
            }
          />
        </label>
        <div className="bz-button-grid">
          <button type="button" onClick={() => applyAlignment(state, dispatch, "align-x")}>
            Align X
          </button>
          <button type="button" onClick={() => applyAlignment(state, dispatch, "align-y")}>
            Align Y
          </button>
          <button type="button" onClick={() => applyAlignment(state, dispatch, "space-x")}>
            Space X
          </button>
          <button type="button" onClick={() => applyAlignment(state, dispatch, "space-y")}>
            Space Y
          </button>
          <button type="button" onClick={() => applyAlignment(state, dispatch, "random-x")}>
            Random X
          </button>
          <button type="button" onClick={() => applyAlignment(state, dispatch, "random-y")}>
            Random Y
          </button>
        </div>
      </section>

      <section>
        <h2>Path</h2>
        <div className="bz-menu-anchor">
          <button type="button" onClick={() => setShapeMenuOpen((open) => !open)}>
            <Plus size={16} />
            Add path
          </button>
          {shapeMenuOpen ? (
            <div className="bz-popup-menu bz-shape-menu">
              <div className="bz-popup-menu-title">Add Shape</div>
              {shapeOptions.map((option) => (
                <button
                  key={option.value}
                  type="button"
                  onClick={() => {
                    dispatch({
                      type: "set-document",
                      label: `Add ${option.label.toLowerCase()}`,
                      document: addShapePath(state.document, option.value)
                    });
                    setShapeMenuOpen(false);
                  }}
                >
                  {option.label}
                </button>
              ))}
            </div>
          ) : null}
        </div>
        <button type="button" onClick={() => subdivideSelectedSegments(state, dispatch)}>
          <Scissors size={16} />
          Subdivide
        </button>
        <button type="button" onClick={() => dispatch({ type: "start-simplify", pointer: state.cursor })}>
          <Minimize2 size={16} />
          Simplify
        </button>
        <label className="bz-check">
          <input
            type="checkbox"
            checked={state.inset.dissolveCrossings}
            onChange={(event) =>
              dispatch({ type: "set-inset-settings", inset: { dissolveCrossings: event.target.checked } })
            }
          />
          Dissolve crossings
        </label>
        <button type="button" onClick={() => selectPattern(state, dispatch, "incoming")}>Incoming</button>
        <button type="button" onClick={() => selectPattern(state, dispatch, "outgoing")}>Outgoing</button>
        <button type="button" onClick={() => selectEveryOther(state, dispatch)}>Every other</button>
      </section>

      <section>
        <h2>Handles</h2>
        <button type="button" onClick={() => applyHandleUtility(state, dispatch, "angle")}>Match angle</button>
        <button type="button" onClick={() => applyHandleUtility(state, dispatch, "length")}>Match length</button>
        <button type="button" onClick={() => rotateSelectedHandles(state, dispatch)}>Rotate 15 deg</button>
      </section>

      <section>
        <h2>Reference</h2>
        <input
          type="file"
          accept="image/png,image/jpeg,image/webp"
          onChange={(event) => {
            const file = event.target.files?.[0];
            if (!file) {
              return;
            }
            const reader = new FileReader();
            reader.addEventListener("load", () => {
              dispatch({
                type: "set-document",
                label: "Load reference image",
                document: {
                  ...state.document,
                  referenceImage: { ...state.document.referenceImage, dataUrl: String(reader.result), visible: true }
                }
              });
            });
            reader.readAsDataURL(file);
          }}
        />
        <label>
          Opacity
          <input
            type="range"
            min="0"
            max="1"
            step="0.05"
            value={state.document.referenceImage.opacity}
            onChange={(event) =>
              dispatch({
                type: "set-document",
                label: "Reference opacity",
                document: {
                  ...state.document,
                  referenceImage: { ...state.document.referenceImage, opacity: Number(event.target.value) }
                }
              })
            }
          />
        </label>
        <button
          type="button"
          disabled={!hasReferenceImage || Boolean(state.modal)}
          aria-pressed={state.backgroundAdjustmentMode}
          className={state.backgroundAdjustmentMode ? "bz-active-button" : undefined}
          onClick={() =>
            dispatch({
              type: state.backgroundAdjustmentMode ? "exit-background-adjustment" : "enter-background-adjustment"
            })
          }
        >
          {state.backgroundAdjustmentMode ? "Adjusting background" : "Adjust background"}
        </button>
        <button
          type="button"
          onClick={() =>
            dispatch({
              type: "set-document",
              label: "Remove reference image",
              document: { ...state.document, referenceImage: { ...state.document.referenceImage, dataUrl: null } }
            })
          }
        >
          <ImageOff size={16} />
          Remove
        </button>
      </section>

      <section>
        <h2>SVG</h2>
        <textarea value={importText} onChange={(event) => setImportText(event.target.value)} placeholder="Paste path d or <path>" />
        <input
          ref={svgImportInputRef}
          className="bz-hidden-file-input"
          type="file"
          accept=".svg,image/svg+xml"
          onChange={(event) => {
            const file = event.target.files?.[0];
            event.currentTarget.value = "";
            if (!file) {
              return;
            }
            file
              .text()
              .then((source) => {
                setImportText(source);
                importSvgSource(source, state.document, dispatch, `Import ${file.name}`);
              })
              .catch((error: unknown) => {
                dispatch({
                  type: "status",
                  status: error instanceof Error ? error.message : `Could not import ${file.name}`
                });
              });
          }}
        />
        <button
          type="button"
          onClick={() => svgImportInputRef.current?.click()}
        >
          <FolderOpen size={16} />
          Import
        </button>
        <button type="button" onClick={() => importSvgSource(importText, state.document, dispatch, "Import SVG path")}>
          Import text
        </button>
        <button type="button" onClick={() => navigator.clipboard.writeText(activePath ? exportPathElement(activePath) : "")}>
          <Copy size={16} />
          Copy path
        </button>
        <button type="button" onClick={() => navigator.clipboard.writeText(pathData)}>
          <Copy size={16} />
          Copy d
        </button>
        <button type="button" onClick={() => downloadSvg(state.document)}>
          <Download size={16} />
          SVG
        </button>
        <textarea value={pathData} readOnly />
      </section>
    </aside>
  );
};

const addShapePath = (document: BezziatorDocument, shape: PrimitiveShape): BezziatorDocument => ({
  ...document,
  paths: [...document.paths, createPrimitivePath(shape)]
});

const isSvgFile = (file: File): boolean =>
  file.type === "image/svg+xml" || file.name.toLowerCase().endsWith(".svg");

const openSvgFile = (file: File, dispatch: Dispatch<EditorAction>): void => {
  file
    .text()
    .then((source) => {
      const paths = importSvgPathElement(source);
      if (paths.length === 0) {
        dispatch({ type: "status", status: `No SVG path data found in ${file.name}` });
        return;
      }
      dispatch({
        type: "restore-working-document",
        document: pathsToDocument(paths),
        history: createHistory(),
        status: `Opened ${file.name}`
      });
    })
    .catch((error: unknown) => {
      dispatch({
        type: "status",
        status: error instanceof Error ? error.message : `Could not open ${file.name}`
      });
    });
};

const importSvgSource = (
  source: string,
  document: BezziatorDocument,
  dispatch: Dispatch<EditorAction>,
  label: string
): void => {
  const paths = importSvgPathElement(source);
  if (paths.length === 0) {
    dispatch({ type: "status", status: "No SVG path data found" });
    return;
  }
  dispatch({ type: "set-document", label, document: { ...document, paths } });
};

const alignmentLabels: Record<AlignmentOperation, string> = {
  "align-x": "Align X",
  "align-y": "Align Y",
  "space-x": "Space X",
  "space-y": "Space Y",
  "random-x": "Random X",
  "random-y": "Random Y"
};

const applyAlignment = (
  state: EditorState,
  dispatch: Dispatch<EditorAction>,
  operation: AlignmentOperation
): void => {
  const result = applyAlignmentOperation(state.document, selectionForEditableScope(state), operation);
  if (result.changedCount === 0) {
    dispatch({ type: "status", status: "Select two or more objects to align or distribute" });
    return;
  }
  dispatch({
    type: "set-document",
    label: `${alignmentLabels[operation]} ${result.changedCount} selected`,
    document: result.document
  });
};

const selectedHandles = (state: EditorState): Array<{ nodeId: string; side: HandleSide; pathId: string }> =>
  [...selectionForEditableScope(state).selected].flatMap((key) => {
    const ref = parseRefKey(key);
    if (!ref || (ref.kind !== "handle-in" && ref.kind !== "handle-out")) {
      return [];
    }
    return [{ pathId: ref.pathId, nodeId: ref.nodeId, side: ref.kind === "handle-in" ? "in" : "out" }];
  });

const applyHandleUtility = (state: EditorState, dispatch: Dispatch<EditorAction>, utility: "angle" | "length"): void => {
  const active = selectionForEditableScope(state).active;
  if (!active || (active.kind !== "handle-in" && active.kind !== "handle-out")) {
    dispatch({ type: "status", status: "Active handle required" });
    return;
  }
  const path = state.document.paths.find((candidate) => candidate.id === active.pathId);
  if (!path || !pathEditable(state, path.id)) {
    return;
  }
  const handles = selectedHandles(state).filter((handle) => handle.pathId === path.id);
  const activeHandle = { nodeId: active.nodeId, side: active.kind === "handle-in" ? "in" : "out" } as const;
  const updatedPath =
    utility === "angle" ? matchHandleAngle(path, handles, activeHandle) : matchHandleLength(path, handles, activeHandle);
  dispatch({
    type: "set-document",
    label: utility === "angle" ? "Match handle angle" : "Match handle length",
    document: { ...state.document, paths: state.document.paths.map((candidate) => (candidate.id === path.id ? updatedPath : candidate)) }
  });
};

const rotateSelectedHandles = (state: EditorState, dispatch: Dispatch<EditorAction>): void => {
  const path = firstEditablePath(state);
  if (!path) {
    return;
  }
  const handles = selectedHandles(state).filter((handle) => handle.pathId === path.id);
  const updatedPath = rotateHandlesBy(path, handles, Math.PI / 12);
  dispatch({
    type: "set-document",
    label: "Rotate handles",
    document: { ...state.document, paths: state.document.paths.map((candidate) => (candidate.id === path.id ? updatedPath : candidate)) }
  });
};

const selectPattern = (state: EditorState, dispatch: Dispatch<EditorAction>, pattern: "incoming" | "outgoing"): void => {
  const path = firstEditablePath(state);
  if (path) {
    dispatch({ type: "select-refs", refs: patternedSelection(path, pattern), additive: false });
  }
};

const selectEveryOther = (state: EditorState, dispatch: Dispatch<EditorAction>): void => {
  const path = firstEditablePath(state);
  if (path) {
    dispatch({ type: "select-refs", refs: everyNthSelection(path, "handle-out", 2), additive: false });
  }
};

const subdivideSelectedSegments = (state: EditorState, dispatch: Dispatch<EditorAction>): void => {
  const result = subdivideSelection(state.document, selectionForEditableScope(state));
  if (result.changedCount === 0) {
    dispatch({ type: "status", status: "Select segment(s) or adjacent nodes first" });
    return;
  }
  dispatch({
    type: "set-document",
    label: `Subdivide ${result.changedCount} ${result.changedCount === 1 ? "segment" : "segments"}`,
    document: result.document
  });
  dispatch({ type: "set-selection", selection: result.selection });
};

const pathEditable = (state: EditorState, pathId: string): boolean =>
  state.mode !== "edit" ||
  (!state.visibility.hiddenPathIds.has(pathId) &&
    (state.visibility.editablePathIds === null || state.visibility.editablePathIds.has(pathId)));

const firstEditablePath = (state: EditorState): EditablePath | undefined =>
  state.document.paths.find((path) => pathEditable(state, path.id));

const downloadSvg = (document: BezziatorDocument): void => {
  const blob = new Blob([exportSvgDocument(document)], { type: "image/svg+xml" });
  const url = URL.createObjectURL(blob);
  const link = window.document.createElement("a");
  link.href = url;
  link.download = "bezziator.svg";
  link.click();
  URL.revokeObjectURL(url);
};
