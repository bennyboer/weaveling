import * as Y from "yjs";
import { EditorState, Plugin, Selection } from "prosemirror-state";
import { EditorView } from "prosemirror-view";
import { baseKeymap, toggleMark } from "prosemirror-commands";
import { keymap } from "prosemirror-keymap";
import {
  redo,
  undo,
  ySyncPlugin,
  yUndoPlugin,
  yUndoPluginKey,
} from "y-prosemirror";

import { SceneSync } from "../sync.js";
import { copiedPicture, holdsAFigure, holdsText } from "./copying.js";
import {
  FigureView,
  assetsIn,
  backIntoFigure,
  captioning,
  clickedFigure,
  leftCaption,
  leftOut,
  placed,
  reassigned,
  removing,
  sizing,
} from "./figures.js";
import { QuotationMarks, clearing } from "./formatting.js";
import { linking, openedLink, unlinking } from "./links.js";
import { Presence } from "./presence.js";
import { assetOf, linkTyped, schema } from "./schema.js";
import {
  markingWhereWritten,
  onEmptyLine,
  selectionTold,
  shownSelection,
} from "./selection.js";
import { textOf, writtenText } from "./text.js";
import { Uploads } from "./uploads.js";
import {
  Walk,
  arrived,
  focusEnd,
  focusStart,
  focusedWhereTheBrowserPutIt,
  landed,
  landedOnAsset,
} from "./walking.js";

export { SyncConnection } from "../sync.js";

const FRAGMENT = "prose";
const SEEDER = 0;
const SEEDED = "seeded";

export class ProseEditor {
  constructor(host, scene, account, onConnected, connection) {
    this.doc = new Y.Doc();
    this.fragment = this.doc.getXmlFragment(FRAGMENT);
    this.sync = new SceneSync(connection, scene, this.doc, onConnected);
    this.presence = new Presence(
      this.sync.awareness,
      this.doc.clientID,
      account,
      connection,
    );
    this.walk = new Walk();
    this.quotationMarks = new QuotationMarks();
    this.labels = {};
    this.uploads = new Uploads({
      labels: () => this.labels,
      redraw: () => this.redraw(),
      refocus: () => this.view.focus(),
    });

    this.changed = () => {};
    this.caretMoved = () => {};
    this.selectionShown = () => {};
    this.toToolbar = () => {};
    this.linkAsked = () => {};
    this.figuresPasted = () => {};
    this.figuresCopied = () => {};
    this.stepTaken = () => {};
    this.pressing = false;
    this.letGo = () => {
      if (this.pressing) {
        this.pressing = false;
        this.tellSelection();
      }
    };
    document.addEventListener("pointerup", this.letGo);

    const editor = this;

    this.view = new EditorView(host, {
      dispatchTransaction: function (tr) {
        if (this.isDestroyed) {
          return;
        }
        if (!tr.selectionSet && !tr.docChanged) {
          const shown = shownSelection(editor.view, tr.doc);

          if (shown && !shown.eq(tr.selection)) {
            tr.setSelection(shown);
          }
        }
        this.updateState(this.state.apply(tr));
        if (tr.docChanged) {
          editor.uploads.mapped(tr.mapping);
          editor.changed(textOf(this.state.doc));
        }
        if ((tr.docChanged || tr.selectionSet) && this.hasFocus()) {
          editor.caretMoved(this.state.selection.head);
        }
        if (tr.docChanged || tr.selectionSet || tr.storedMarksSet) {
          editor.tellSelection();
        }
      },
      attributes: () => ({
        role: "textbox",
        "aria-multiline": "true",
        "aria-label": host.dataset.label ?? "",
        spellcheck:
          host.closest("[spellcheck]")?.getAttribute("spellcheck") ?? "true",
      }),
      nodeViews: {
        figure: (node) => new FigureView(node, () => editor.labels),
      },
      state: EditorState.create({ schema, plugins: this.plugins() }),
    });
    this.sync.whenSynced(() => this.seedAnEmptyScene());
    const steps = this.steps();
    steps.on("stack-item-added", ({ type }) => {
      if (type === "undo" && !steps.redoing) {
        this.stepTaken();
      }
    });
    this.spelling = new MutationObserver((changes) => {
      if (
        changes.some(
          (change) => !change.target.classList.contains("ProseMirror"),
        )
      ) {
        this.view.setProps({});
      }
    });
    this.spelling.observe(document.documentElement, {
      attributeFilter: ["spellcheck"],
      subtree: true,
    });
  }

  plugins() {
    return [
      new Plugin({
        props: {
          handleKeyDown: (view) => {
            const shown = shownSelection(view, view.state.doc);

            if (shown && !shown.eq(view.state.selection)) {
              view.dispatch(view.state.tr.setSelection(shown));
            }

            return false;
          },
          handleDOMEvents: {
            pointerdown: () => {
              this.pressing = true;
              this.selectionShown("");

              return false;
            },
            blur: (_, event) => {
              if (!event.relatedTarget?.closest?.(".formatting, .adding")) {
                this.selectionShown("");
              }

              return false;
            },
            focus: (view) => {
              this.presence.holdTheCaret();

              return focusedWhereTheBrowserPutIt(view);
            },
            copy: (view) => this.copied(view),
            cut: (view) => this.copied(view),
          },
          handleClick: (view, pos, event) => openedLink(view, pos, event),
          handleClickOn: (view, _, node, at, event) =>
            clickedFigure(view, node, at, event),
          handlePaste: (view, event) =>
            !holdsAFigure(event.clipboardData) &&
            !holdsText(event.clipboardData) &&
            this.uploads.given(
              event.clipboardData?.files,
              view.state.selection.from,
            ),
          handleDrop: (view, event) => {
            if (holdsAFigure(event.dataTransfer)) {
              return false;
            }
            const dropped = view.posAtCoords({
              left: event.clientX,
              top: event.clientY,
            });

            return this.uploads.given(
              event.dataTransfer?.files,
              dropped?.pos ?? view.state.selection.from,
            );
          },
          transformPasted: (slice) => {
            const pasted = assetsIn(slice.content);
            if (pasted.length > 0) {
              queueMicrotask(() => this.figuresPasted(pasted));
            }

            return slice;
          },
          handleTextInput: (view, from, to, text) =>
            this.quotationMarks.typed(view, from, to, text),
          clipboardTextSerializer: (slice) => writtenText(slice.content),
        },
      }),
      markingWhereWritten(),
      captioning(),
      this.uploads.plugin(),
      ySyncPlugin(this.fragment),
      this.presence.cursors(),
      yUndoPlugin(),
      keymap({
        "Mod-i": toggleMark(schema.marks.em),
        "Mod-b": toggleMark(schema.marks.strong),
        "Mod-Shift-2": (state, dispatch) =>
          this.quotationMarks.quoting(state, dispatch),
        "Mod-k": (state) => {
          if (state.selection.empty) {
            return false;
          }
          this.linkAsked();

          return true;
        },
        "Alt-F10": (state) => {
          if (state.selection.empty && !onEmptyLine(state)) {
            return false;
          }
          this.toToolbar();

          return true;
        },
      }),
      keymap({
        Enter: (state, dispatch) =>
          leftCaption(state, dispatch) || this.walk.breakAtEnd(state, dispatch),
        Backspace: (state, dispatch) => backIntoFigure(state, dispatch),
        ...this.walk.keys(),
      }),
      keymap(baseKeymap),
    ];
  }

  tellSelection() {
    const inToolbar = document.activeElement?.closest?.(".formatting, .adding");
    if (this.pressing || !this.view || (!this.view.hasFocus() && !inToolbar)) {
      return;
    }
    this.selectionShown(selectionTold(this.view));
  }

  command(command) {
    command(this.view.state, (tr) => this.view.dispatch(tr));
    this.tellSelection();
  }

  redraw() {
    if (this.view && !this.view.isDestroyed) {
      this.view.dispatch(this.view.state.tr.setMeta("uploads", true));
      this.tellSelection();
    }
  }

  onChanged(changed) {
    this.changed = changed;

    if (this.sync.synced) {
      changed(textOf(this.view.state.doc));
    }
  }

  onBreaking(breaking) {
    this.walk.breaking = breaking;
  }

  onCaretMoved(caretMoved) {
    this.caretMoved = caretMoved;
  }

  onPresent(present) {
    this.presence.onPresent(present);
  }

  onSelectionShown(shown) {
    this.selectionShown = shown;
  }

  onToToolbar(toToolbar) {
    this.toToolbar = toToolbar;
  }

  /// Gives an empty scene its first paragraph outside any history, so undoing the first words leaves it.
  /// Every editor writes the same one as the same writer, so writing it at once still makes one.
  seedAnEmptyScene() {
    if (this.fragment.length > 0) {
      return;
    }
    const seeding = new Y.Doc();
    seeding.clientID = SEEDER;
    seeding.getXmlFragment(FRAGMENT).insert(0, [new Y.XmlElement("paragraph")]);
    Y.applyUpdate(this.doc, Y.encodeStateAsUpdate(seeding), SEEDED);
    seeding.destroy();
  }

  onStepTaken(taken) {
    this.stepTaken = taken;
  }

  steps() {
    return yUndoPluginKey.getState(this.view.state).undoManager;
  }

  undoStep() {
    return this.walkedBack(undo);
  }

  redoStep() {
    return this.walkedBack(redo);
  }

  walkedBack(walking) {
    const walked = walking(this.view.state);
    if (walked) {
      this.view.dispatch(
        this.view.state.tr.scrollIntoView().setMeta("addToHistory", false),
      );
      this.view.focus();
      this.tellSelection();
    }

    return walked;
  }

  stopCapturing() {
    this.steps().stopCapturing();
  }

  onSaving(saving) {
    this.sync.onSaving(saving);
  }

  onLeaving(leaving) {
    this.walk.leaving = leaving;
  }

  onSelecting(selecting) {
    this.walk.selecting = selecting;
  }

  toggleBold() {
    this.command(toggleMark(schema.marks.strong));
  }

  toggleItalic() {
    this.command(toggleMark(schema.marks.em));
  }

  quoteSelection() {
    this.command((state, dispatch) =>
      this.quotationMarks.quoting(state, dispatch),
    );
  }

  clearFormatting() {
    this.command(clearing);
  }

  setQuotationMarks(opening, closing) {
    this.quotationMarks.set(opening, closing);
  }

  onLinkAsked(linkAsked) {
    this.linkAsked = linkAsked;
  }

  setLink(typed) {
    const href = linkTyped(typed);
    if (!href) {
      return false;
    }
    this.command(linking(href));

    return true;
  }

  removeLink() {
    this.command(unlinking);
  }

  copied(view) {
    const copied = assetsIn(view.state.selection.content().content);
    if (copied.length > 0) {
      this.figuresCopied(copied);
    }

    return copiedPicture(view);
  }

  onFiguresCopied(figuresCopied) {
    this.figuresCopied = figuresCopied;
  }

  leaveOut(asset) {
    const tr = leftOut(this.view.state, asset);
    if (tr.docChanged) {
      this.view.dispatch(tr);
    }
  }

  onFiguresPasted(figuresPasted) {
    this.figuresPasted = figuresPasted;
  }

  replaceAsset(old, copy) {
    const tr = reassigned(this.view.state, old, copy);
    if (tr.docChanged) {
      this.view.dispatch(tr);
    }
  }

  onImagesGiven(imagesGiven) {
    this.uploads.imagesGiven = imagesGiven;
  }

  setLabels(told) {
    this.labels = JSON.parse(told);
  }

  askedForImage() {
    return this.uploads.waitFor(this.view.state.selection.from);
  }

  insertFigure(asset, ticket) {
    const at = this.uploads.placeOf(ticket);
    if (at === undefined || !assetOf(asset)) {
      return;
    }
    const { tr, after } = placed(this.view.state, asset, at);
    this.view.dispatch(tr);
    this.uploads.movedTo(ticket, after);
  }

  insertChosen(asset, ticket) {
    this.insertFigure(asset, ticket);
    this.forgetWaiting(ticket);
  }

  forgetWaiting(ticket) {
    this.uploads.forget(ticket);
  }

  uploadStarted(ticket, nth, name, label) {
    this.uploads.started(ticket, nth, name, label);
  }

  uploadProgress(ticket, nth, fraction) {
    this.uploads.progressed(ticket, nth, fraction);
  }

  uploadRefused(ticket, nth, told) {
    this.uploads.refused(ticket, nth, told);
  }

  uploadDone(ticket, nth) {
    this.uploads.done(ticket, nth);
  }

  setFigureSize(size) {
    this.command(sizing(size));
  }

  removeFigure() {
    this.command(removing);
    this.view.focus();
  }

  writtenText() {
    return writtenText(this.view.state.doc);
  }

  seed(text) {
    const tr = this.view.state.tr;
    text.split("\n").forEach((line, nth) => {
      if (nth > 0) {
        tr.split(Selection.atEnd(tr.doc).from);
      }
      if (line !== "") {
        tr.insertText(line, Selection.atEnd(tr.doc).from);
      }
    });

    this.view.dispatch(tr);
    focusEnd(this.view);
    this.tellSelection();
  }

  landAt(at) {
    this.sync.whenSynced(() => landed(this.view, at));
  }

  landOnAsset(asset) {
    this.sync.whenSynced(() => {
      landedOnAsset(this.view, asset);
      this.tellSelection();
    });
  }

  arriveWhenSynced(towards) {
    this.sync.whenSynced(() => arrived(this.view, towards));
  }

  focusStart() {
    focusStart(this.view);
  }

  focusEnd() {
    focusEnd(this.view);
  }

  focus() {
    this.view.focus();
    this.tellSelection();
  }

  destroy() {
    document.removeEventListener("pointerup", this.letGo);
    this.spelling.disconnect();
    this.presence.destroy();
    this.view.destroy();
    this.sync.destroy();
    this.doc.destroy();
  }
}
