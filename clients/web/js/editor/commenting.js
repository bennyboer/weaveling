import { Plugin, PluginKey } from "prosemirror-state";
import { Decoration, DecorationSet } from "prosemirror-view";

import { commentOf, schema } from "./schema.js";

const commentingKey = new PluginKey("commenting");
const VISIBILITIES = ["members", "readers", "private"];

export function commenting() {
  return new Plugin({
    key: commentingKey,
    state: {
      init: () => ({ seen: new Map(), held: null }),
      apply: (tr, was) => {
        const told = tr.getMeta(commentingKey) ?? {};
        const held =
          "held" in told ? told.held : mappedRange(was.held, tr.mapping);

        return { seen: told.seen ?? was.seen, held };
      },
    },
    appendTransaction: (trs, _, state) => movedByAPaste(trs, state),
    props: {
      decorations: (state) => drawn(state),
    },
  });
}

export function holdingTheSelection(state) {
  const { from, to, empty } = state.selection;

  return state.tr
    .setMeta(commentingKey, { held: empty ? null : { from, to } })
    .setMeta("addToHistory", false);
}

export function lettingGo(state) {
  return commentingKey.getState(state)?.held
    ? state.tr.setMeta(commentingKey, { held: null }).setMeta("addToHistory", false)
    : null;
}

export function markedWhereHeld(state, id) {
  const held = commentingKey.getState(state)?.held;
  if (!held || held.from >= held.to || !commentOf(id)) {
    return null;
  }

  return state.tr
    .addMark(held.from, held.to, schema.marks.comment.create({ id }))
    .setMeta(commentingKey, { held: null })
    .setMeta("addToHistory", false);
}

export function seeing(state, told) {
  const seen = new Map();
  for (const { id, visibility } of told) {
    seen.set(id, VISIBILITIES.includes(visibility) ? visibility : "members");
  }

  return state.tr.setMeta(commentingKey, { seen }).setMeta("addToHistory", false);
}

export function commentsIn(doc) {
  const ids = new Set();
  doc.descendants((node) => {
    for (const mark of node.marks) {
      if (mark.type === schema.marks.comment) {
        ids.add(mark.attrs.id);
      }
    }
  });

  return [...ids].sort();
}

function drawn(state) {
  const { seen, held } = commentingKey.getState(state);
  const decorations = [];
  state.doc.descendants((node, at) => {
    if (!node.isText) {
      return;
    }
    const shown = node.marks
      .filter((mark) => mark.type === schema.marks.comment && seen.has(mark.attrs.id))
      .map((mark) => seen.get(mark.attrs.id));
    if (shown.length > 0) {
      const only = shown.every((visibility) => visibility === "private");
      decorations.push(
        Decoration.inline(at, at + node.nodeSize, {
          class: only ? "commented only-me" : "commented",
        }),
      );
    }
  });
  if (held && held.from < held.to) {
    decorations.push(
      Decoration.inline(held.from, held.to, { class: "being-commented" }),
    );
  }

  return DecorationSet.create(state.doc, decorations);
}

function mappedRange(range, mapping) {
  if (!range) {
    return null;
  }
  const from = mapping.map(range.from, 1);
  const to = mapping.map(range.to, -1);

  return from < to ? { from, to } : null;
}

function movedByAPaste(trs, state) {
  const pasted = trs.flatMap((tr) =>
    tr.getMeta("uiEvent") === "paste" ? rangesChangedBy(tr, trs) : [],
  );
  if (pasted.length === 0) {
    return null;
  }
  const moved = new Set();
  for (const { from, to } of pasted) {
    state.doc.nodesBetween(from, to, (node) => {
      for (const mark of node.marks) {
        if (mark.type === schema.marks.comment) {
          moved.add(mark.attrs.id);
        }
      }
    });
  }
  const tr = state.tr;
  state.doc.descendants((node, at) => {
    if (!node.isText) {
      return;
    }
    for (const mark of node.marks) {
      if (mark.type === schema.marks.comment && moved.has(mark.attrs.id)) {
        for (const { from, to } of outside(at, at + node.nodeSize, pasted)) {
          tr.removeMark(from, to, mark);
        }
      }
    }
  });

  return tr.docChanged ? tr : null;
}

function outside(from, to, pasted) {
  let left = [{ from, to }];
  for (const range of pasted) {
    left = left.flatMap((part) =>
      [
        { from: part.from, to: Math.min(part.to, range.from) },
        { from: Math.max(part.from, range.to), to: part.to },
      ].filter((piece) => piece.from < piece.to),
    );
  }

  return left;
}

function rangesChangedBy(tr, trs) {
  const later = trs.slice(trs.indexOf(tr) + 1);
  const ranges = [];
  tr.mapping.maps.forEach((map, nth) => {
    map.forEach((_, __, newStart, newEnd) => {
      let from = tr.mapping.slice(nth + 1).map(newStart, -1);
      let to = tr.mapping.slice(nth + 1).map(newEnd, 1);
      for (const next of later) {
        from = next.mapping.map(from, -1);
        to = next.mapping.map(to, 1);
      }
      if (from < to) {
        ranges.push({ from, to });
      }
    });
  });

  return ranges;
}
