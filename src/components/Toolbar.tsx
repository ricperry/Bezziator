import { MousePointer2, Move, PenLine, RotateCw, Scaling, Undo2, Redo2 } from "lucide-react";
import type { Dispatch } from "react";
import type { EditorAction, EditorState } from "../editor/state";

type Props = {
  state: EditorState;
  dispatch: Dispatch<EditorAction>;
};

export const Toolbar = ({ state, dispatch }: Props) => (
  <header className="bz-toolbar">
    <div className="bz-title">Bezziator</div>
    <button type="button" onClick={() => dispatch({ type: "toggle-mode" })}>
      <MousePointer2 size={16} />
      {state.mode === "edit" ? "Edit" : "Object"}
    </button>
    <button
      type="button"
      className={state.segmentTool ? "bz-active-button" : undefined}
      aria-pressed={Boolean(state.segmentTool)}
      title="Activate Segment sub-mode"
      onClick={() => dispatch({ type: "activate-segment-tool" })}
    >
      <PenLine size={16} />
      Segment
    </button>
    <button type="button" onClick={() => dispatch({ type: "start-modal", kind: "move", pointer: state.cursor })}>
      <Move size={16} />
      Move
    </button>
    <button type="button" onClick={() => dispatch({ type: "start-modal", kind: "scale", pointer: state.cursor })}>
      <Scaling size={16} />
      Scale
    </button>
    <button type="button" onClick={() => dispatch({ type: "start-modal", kind: "rotate", pointer: state.cursor })}>
      <RotateCw size={16} />
      Rotate
    </button>
    <button type="button" onClick={() => dispatch({ type: "undo" })} title="Undo">
      <Undo2 size={16} />
    </button>
    <button type="button" onClick={() => dispatch({ type: "redo" })} title="Redo">
      <Redo2 size={16} />
    </button>
    <div className="bz-toolbar-spacer" />
    <span>{state.selection.selected.size} selected</span>
  </header>
);
