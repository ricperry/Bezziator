import type { BezziatorDocument } from "./types";
import { cloneDocument, normalizeDocument } from "./document";

export type HistoryEntry = {
  label: string;
  before: BezziatorDocument;
  after: BezziatorDocument;
};

export type HistoryState = {
  undoStack: HistoryEntry[];
  redoStack: HistoryEntry[];
};

export const createHistory = (): HistoryState => ({
  undoStack: [],
  redoStack: []
});

export const cloneHistory = (history: HistoryState): HistoryState => ({
  undoStack: history.undoStack.map(cloneHistoryEntry),
  redoStack: history.redoStack.map(cloneHistoryEntry)
});

export const normalizeHistory = (history: HistoryState): HistoryState => ({
  undoStack: history.undoStack.map(normalizeHistoryEntry),
  redoStack: history.redoStack.map(normalizeHistoryEntry)
});

export const pushHistory = (
  history: HistoryState,
  label: string,
  before: BezziatorDocument,
  after: BezziatorDocument
): HistoryState => ({
  undoStack: [...history.undoStack, { label, before: cloneDocument(before), after: cloneDocument(after) }],
  redoStack: []
});

export const undo = (
  history: HistoryState,
  current: BezziatorDocument
): { history: HistoryState; document: BezziatorDocument } => {
  const entry = history.undoStack.at(-1);
  if (!entry) {
    return { history, document: current };
  }
  return {
    history: {
      undoStack: history.undoStack.slice(0, -1),
      redoStack: [...history.redoStack, { ...entry, after: cloneDocument(current) }]
    },
    document: cloneDocument(entry.before)
  };
};

export const redo = (
  history: HistoryState,
  current: BezziatorDocument
): { history: HistoryState; document: BezziatorDocument } => {
  const entry = history.redoStack.at(-1);
  if (!entry) {
    return { history, document: current };
  }
  return {
    history: {
      undoStack: [...history.undoStack, { ...entry, before: cloneDocument(current) }],
      redoStack: history.redoStack.slice(0, -1)
    },
    document: cloneDocument(entry.after)
  };
};

const cloneHistoryEntry = (entry: HistoryEntry): HistoryEntry => ({
  label: entry.label,
  before: cloneDocument(entry.before),
  after: cloneDocument(entry.after)
});

const normalizeHistoryEntry = (entry: HistoryEntry): HistoryEntry => ({
  label: entry.label,
  before: cloneDocument(normalizeDocument(entry.before)),
  after: cloneDocument(normalizeDocument(entry.after))
});
