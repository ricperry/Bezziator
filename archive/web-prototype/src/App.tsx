import { useCallback, useEffect, useReducer, useRef, useState, type CSSProperties } from "react";
import { PaperCanvas, type PaperCanvasHandle } from "./canvas/PaperCanvas";
import { HintsOverlay } from "./components/HintsOverlay";
import { SidePanel } from "./components/SidePanel";
import { StatusBar } from "./components/StatusBar";
import { Toolbar } from "./components/Toolbar";
import { applyNodeTypeToSelection, type NodeType } from "./core/handles";
import { parseRefKey } from "./core/refs";
import { controlPointForRef } from "./core/selection";
import type { Vec2 } from "./core/types";
import { vec } from "./core/vec";
import { createInitialEditorState, editorReducer, selectionForEditableScope, type EditorAction } from "./editor/state";
import { downloadWorkingDocumentFile } from "./editor/workingDocumentFile";
import "./styles.css";

const PANEL_MIN_WIDTH = 280;
const PANEL_MAX_WIDTH = 560;
const WORKSPACE_MIN_WIDTH = 320;
const DEFAULT_PANEL_WIDTH = 320;

const REFOCUS_ACTION_TYPES = new Set<EditorAction["type"]>([
  "set-document",
  "replace-document",
  "restore-working-document",
  "set-selection",
  "select-ref",
  "select-refs",
  "clear-selection",
  "select-all",
  "toggle-mode",
  "toggle-focus-selection",
  "hide-selection",
  "show-hidden",
  "set-cursor",
  "set-inset-settings",
  "toggle-selection-frame",
  "activate-segment-tool",
  "cancel-segment-tool",
  "complete-segment-tool",
  "segment-click",
  "enter-background-adjustment",
  "exit-background-adjustment",
  "start-modal",
  "start-endpoint-extrude",
  "start-inset",
  "start-subdivide",
  "update-subdivide-count",
  "confirm-subdivide",
  "cancel-subdivide",
  "start-simplify",
  "update-simplify",
  "confirm-simplify",
  "cancel-simplify",
  "confirm-modal",
  "cancel-modal",
  "undo",
  "redo",
  "status"
]);

const isFormFieldFocused = (element: Element | null): boolean =>
  element instanceof HTMLInputElement ||
  element instanceof HTMLTextAreaElement ||
  element instanceof HTMLSelectElement ||
  (element instanceof HTMLElement && element.isContentEditable);

export const App = () => {
  const [state, rawDispatch] = useReducer(editorReducer, undefined, createInitialEditorState);
  const [panelWidth, setPanelWidth] = useState(DEFAULT_PANEL_WIDTH);
  const [nodeTypeMenuPosition, setNodeTypeMenuPosition] = useState<Vec2 | null>(null);
  const [cursorMenuPosition, setCursorMenuPosition] = useState<Vec2 | null>(null);
  const [placingCursor, setPlacingCursor] = useState(false);
  const [showHints, setShowHints] = useState(true);
  const draggingSplitter = useRef(false);
  const canvasHandleRef = useRef<PaperCanvasHandle | null>(null);
  const stateRef = useRef(state);
  const scopedSelection = selectionForEditableScope(state);
  const selectedAnchorCount = [...scopedSelection.selected].filter((key) => parseRefKey(key)?.kind === "anchor").length;

  stateRef.current = state;

  const dispatch = useCallback((action: EditorAction) => {
    rawDispatch(action);
    if (!REFOCUS_ACTION_TYPES.has(action.type)) {
      return;
    }
    queueMicrotask(() => {
      if (!isFormFieldFocused(document.activeElement)) {
        canvasHandleRef.current?.focus();
      }
    });
  }, []);

  const clampPanelWidth = useCallback((width: number): number => {
    const availableWidth = window.innerWidth;
    const maxForViewport = Math.max(PANEL_MIN_WIDTH, availableWidth - WORKSPACE_MIN_WIDTH);
    const maxWidth = Math.min(PANEL_MAX_WIDTH, maxForViewport);
    return Math.min(Math.max(width, PANEL_MIN_WIDTH), maxWidth);
  }, []);

  useEffect(() => {
    const handlePointerMove = (event: PointerEvent) => {
      if (!draggingSplitter.current) {
        return;
      }
      setPanelWidth(clampPanelWidth(event.clientX));
    };
    const stopDragging = () => {
      draggingSplitter.current = false;
      document.body.classList.remove("bz-resizing");
    };
    const handleResize = () => {
      setPanelWidth((width) => clampPanelWidth(width));
    };
    const handlePointerDown = (event: PointerEvent) => {
      const target = event.target;
      if (target instanceof Element && target.closest(".bz-popup-menu")) {
        return;
      }
      setNodeTypeMenuPosition(null);
      setCursorMenuPosition(null);
    };
    window.addEventListener("pointermove", handlePointerMove);
    window.addEventListener("pointerup", stopDragging);
    window.addEventListener("resize", handleResize);
    window.addEventListener("pointerdown", handlePointerDown);
    return () => {
      window.removeEventListener("pointermove", handlePointerMove);
      window.removeEventListener("pointerup", stopDragging);
      window.removeEventListener("resize", handleResize);
      window.removeEventListener("pointerdown", handlePointerDown);
    };
  }, [clampPanelWidth]);

  const saveWorkingDocument = useCallback(() => {
    downloadWorkingDocumentFile(stateRef.current);
    dispatch({ type: "status", status: "Saved Bezziator document" });
  }, [dispatch]);

  useEffect(() => {
    const handleKeyDown = (event: KeyboardEvent) => {
      if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === "s") {
        event.preventDefault();
        event.stopPropagation();
        saveWorkingDocument();
      }
    };
    window.addEventListener("keydown", handleKeyDown, { capture: true });
    return () => {
      window.removeEventListener("keydown", handleKeyDown, { capture: true });
    };
  }, [saveWorkingDocument]);

  return (
    <div className="bz-app">
      <Toolbar state={state} dispatch={dispatch} />
      <main className="bz-main" style={{ "--bz-panel-width": `${panelWidth}px` } as CSSProperties}>
        <SidePanel state={state} dispatch={dispatch} onSaveWorkingDocument={saveWorkingDocument} />
        <div
          aria-label="Resize settings panel"
          aria-orientation="vertical"
          className="bz-splitter"
          role="separator"
          tabIndex={0}
          onPointerDown={(event) => {
            event.currentTarget.setPointerCapture(event.pointerId);
            draggingSplitter.current = true;
            document.body.classList.add("bz-resizing");
          }}
          onKeyDown={(event) => {
            if (event.key === "ArrowLeft") {
              event.preventDefault();
              setPanelWidth((width) => clampPanelWidth(width - 16));
            }
            if (event.key === "ArrowRight") {
              event.preventDefault();
              setPanelWidth((width) => clampPanelWidth(width + 16));
            }
          }}
        />
        <div className="bz-workspace">
          <PaperCanvas
            ref={canvasHandleRef}
            state={state}
            dispatch={dispatch}
            placingCursor={placingCursor}
            onCursorPlaced={() => setPlacingCursor(false)}
            onToggleHints={() => setShowHints((visible) => !visible)}
            onSaveWorkingDocument={saveWorkingDocument}
            onOpenNodeTypeMenu={(position) => {
              if (selectedAnchorCount === 0) {
                dispatch({ type: "status", status: "Select one or more nodes before pressing V" });
                return;
              }
              setNodeTypeMenuPosition(position);
              setCursorMenuPosition(null);
            }}
            onOpenCursorMenu={(position) => {
              setCursorMenuPosition(position);
              setNodeTypeMenuPosition(null);
            }}
          />
          {showHints ? <HintsOverlay state={state} placingCursor={placingCursor} /> : null}
        </div>
        {nodeTypeMenuPosition ? (
          <NodeTypeMenu
            anchorCount={selectedAnchorCount}
            position={nodeTypeMenuPosition}
            onApply={(nodeType) => {
              const result = applyNodeTypeToSelection(state.document, selectionForEditableScope(state), nodeType);
              if (result.changedCount === 0) {
                dispatch({ type: "status", status: "Select one or more nodes before changing type" });
              } else {
                dispatch({
                  type: "set-document",
                  label: `${result.changedCount} ${result.changedCount === 1 ? "node" : "nodes"} set to ${nodeTypeLabel(nodeType)}`,
                  document: result.document
                });
              }
              setNodeTypeMenuPosition(null);
            }}
            onClose={() => setNodeTypeMenuPosition(null)}
          />
        ) : null}
        {cursorMenuPosition ? (
          <CursorMenu
            position={cursorMenuPosition}
            onApply={(action) => {
              if (action === "origin") {
                dispatch({ type: "set-cursor", cursor: vec(0, 0) });
              }
              if (action === "center") {
                dispatch({
                  type: "set-cursor",
                  cursor: vec(state.document.page.width / 2, state.document.page.height / 2)
                });
              }
              if (action === "active") {
                const activePoint = state.selection.active
                  ? controlPointForRef(state.document, state.selection.active)
                  : null;
                if (activePoint) {
                  dispatch({ type: "set-cursor", cursor: activePoint });
                } else {
                  dispatch({ type: "status", status: "No active object for 2D cursor" });
                }
              }
              if (action === "free") {
                setPlacingCursor(true);
                dispatch({ type: "status", status: "Click the canvas to place the 2D cursor" });
              }
              setCursorMenuPosition(null);
            }}
            onClose={() => setCursorMenuPosition(null)}
          />
        ) : null}
      </main>
      <StatusBar state={state} />
    </div>
  );
};

type NodeTypeMenuProps = {
  anchorCount: number;
  position: Vec2;
  onApply: (nodeType: NodeType) => void;
  onClose: () => void;
};

const nodeTypeOptions: Array<{ value: NodeType; label: string }> = [
  { value: "free", label: "Free" },
  { value: "vector", label: "Vector" },
  { value: "smooth", label: "Smooth" },
  { value: "symmetrical", label: "Symmetrical" },
  { value: "auto", label: "Auto-smooth" }
];

const NodeTypeMenu = ({ anchorCount, position, onApply, onClose }: NodeTypeMenuProps) => (
  <div
    className="bz-popup-menu bz-node-menu"
    style={{ left: `${position.x}px`, top: `${position.y}px` }}
    onKeyDown={(event) => {
      if (event.key === "Escape") {
        onClose();
      }
    }}
  >
    <div className="bz-node-menu-title">{anchorCount} selected</div>
    {nodeTypeOptions.map((option) => (
      <button key={option.value} type="button" onClick={() => onApply(option.value)}>
        {option.label}
      </button>
    ))}
  </div>
);

const nodeTypeLabel = (nodeType: NodeType): string =>
  nodeType === "auto" ? "Auto-smooth" : nodeType[0]!.toUpperCase() + nodeType.slice(1);

type CursorMenuProps = {
  position: Vec2;
  onApply: (action: "origin" | "center" | "active" | "free") => void;
  onClose: () => void;
};

const CursorMenu = ({ position, onApply, onClose }: CursorMenuProps) => (
  <div
    className="bz-popup-menu bz-cursor-menu"
    style={{ left: `${position.x}px`, top: `${position.y}px` }}
    onKeyDown={(event) => {
      if (event.key === "Escape") {
        onClose();
      }
    }}
  >
    <div className="bz-popup-menu-title">2D Cursor</div>
    <button type="button" onClick={() => onApply("origin")}>
      Page origin
    </button>
    <button type="button" onClick={() => onApply("center")}>
      Page center
    </button>
    <button type="button" onClick={() => onApply("active")}>
      Active object
    </button>
    <button type="button" onClick={() => onApply("free")}>
      Free placement
    </button>
  </div>
);
