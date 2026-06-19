import type { EditorState } from "../editor/state";

export const StatusBar = ({ state }: { state: EditorState }) => (
  <footer className="bz-status">
    <span>{state.status}</span>
    <span>{state.mode === "edit" ? "Edit Mode" : "Object Mode"}</span>
    <span>Zoom {Math.round(state.viewport.zoom * 100)}%</span>
  </footer>
);
