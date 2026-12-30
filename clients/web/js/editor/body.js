import * as Y from "yjs";
import {
  defaultDeleteFilter,
  defaultProtectedNodes,
  ySyncPluginKey,
} from "y-prosemirror";

import { SceneSync } from "../sync.js";

export const FRAGMENT = "prose";
const SEEDER = 0;
const SEEDED = "seeded";

/// A scene's text as this tab holds it: its document, kept in sync, and the history of the author's own changes.
/// An editor draws it while the scene is near. It outlives the editor while the history still holds steps in it,
/// so those steps can be undone after the scene was let go.
export class SceneBody {
  /// The body of the scene on this connection, made if there is none yet.
  static of(connection, scene) {
    let body = connection.bodies.get(scene);
    if (!body) {
      body = new SceneBody(connection, scene);
      connection.bodies.set(scene, body);
    }

    return body;
  }

  constructor(connection, scene) {
    this.connection = connection;
    this.scene = scene;
    this.doc = new Y.Doc();
    this.fragment = this.doc.getXmlFragment(FRAGMENT);
    this.sync = new SceneSync(connection, scene, this.doc, () => {});
    this.steps = new Y.UndoManager(this.fragment, {
      trackedOrigins: new Set([ySyncPluginKey]),
      deleteFilter: (item) => defaultDeleteFilter(item, defaultProtectedNodes),
      captureTransaction: (tr) => tr.meta.get("addToHistory") !== false,
    });
    this.steps.destroy = () => {};
    this.drawing = 0;
    this.kept = connection.keptScenes.has(scene);
    this.destroyed = false;
    this.sync.whenSynced(() => this.seedIfEmpty());
  }

  /// Gives an empty scene its first paragraph outside any history, so undoing the first words leaves it.
  /// Every tab writes the same one as the same writer, so writing it at once still makes one.
  seedIfEmpty() {
    if (this.destroyed || this.fragment.length > 0) {
      return;
    }
    const seeding = new Y.Doc();
    seeding.clientID = SEEDER;
    seeding.getXmlFragment(FRAGMENT).insert(0, [new Y.XmlElement("paragraph")]);
    Y.applyUpdate(this.doc, Y.encodeStateAsUpdate(seeding), SEEDED);
    seeding.destroy();
  }

  drawn(onConnected) {
    this.drawing += 1;
    this.sync.onConnected = onConnected;
  }

  /// An editor no longer draws the scene. What it was told to call is forgotten, as it is gone.
  /// Unless the history keeps it, the body goes too.
  letGo() {
    this.drawing -= 1;
    if (this.drawing > 0 || this.destroyed) {
      return;
    }
    this.sync.onConnected = () => {};
    this.sync.saving = () => {};
    this.sync.awareness.setLocalState(null);
    if (!this.kept) {
      this.destroy();
    }
  }

  keep(kept) {
    this.kept = kept;
    if (!kept && this.drawing === 0) {
      this.destroy();
    }
  }

  undo() {
    return this.steps.undo() != null;
  }

  redo() {
    return this.steps.redo() != null;
  }

  destroy() {
    if (this.destroyed) {
      return;
    }
    this.destroyed = true;
    if (this.connection.bodies.get(this.scene) === this) {
      this.connection.bodies.delete(this.scene);
    }
    Y.UndoManager.prototype.destroy.call(this.steps);
    this.sync.destroy();
    this.doc.destroy();
  }
}
