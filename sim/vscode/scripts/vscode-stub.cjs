// Just enough of the editor's API to activate the extension outside VS Code.
//
// This is not the editor and cannot stand in for one — it is the surface `activate` touches, so
// the harness can prove that the manifest's promises are registered and that activation does not
// throw. Everything it records is inspected by `scripts/activate.mjs`.

const record = {
  commands: [],
  views: [],
  trees: [],
  configs: [],
  factories: [],
};

class Disposable {
  constructor(fn) {
    this.fn = fn;
  }
  dispose() {
    this.fn?.();
  }
}

class EventEmitter {
  constructor() {
    this.listeners = [];
    this.event = (listener) => {
      this.listeners.push(listener);
      return new Disposable(() => {});
    };
  }
  fire(value) {
    for (const listener of this.listeners) listener(value);
  }
}

class TreeItem {
  constructor(label, state) {
    this.label = label;
    this.collapsibleState = state;
  }
}

class ThemeIcon {
  constructor(id) {
    this.id = id;
  }
}

class MarkdownString {
  constructor(value) {
    this.value = value;
  }
}

class ThemeColor {
  constructor(id) {
    this.id = id;
  }
}

class DebugAdapterInlineImplementation {
  constructor(implementation) {
    this.implementation = implementation;
    this.type = "implementation";
  }
  dispose() {
    this.implementation.dispose?.();
  }
}

module.exports = {
  record,
  EventEmitter,
  TreeItem,
  ThemeIcon,
  MarkdownString,
  ThemeColor,
  DebugAdapterInlineImplementation,
  StatusBarAlignment: { Left: 1 },
  // A provider that draws a tree asks for these; without them `getTreeItem` throws and the view is
  // empty in the editor with nothing in the log — the failure mode this stub exists to catch.
  TreeItemCollapsibleState: { None: 0, Collapsed: 1, Expanded: 2 },
  ViewColumn: { Active: -1 },
  ExtensionMode: { Development: 2, Production: 1, Test: 3 },
  window: {
    createOutputChannel: () => ({ appendLine() {}, dispose() {} }),
    createStatusBarItem: () => ({ show() {}, hide() {}, dispose() {} }),
    setStatusBarMessage: () => new Disposable(),
    registerWebviewViewProvider: (id, provider) => {
      record.views.push([id, provider]);
      return new Disposable();
    },
    registerTreeDataProvider: (id, provider) => {
      record.trees.push([id, provider]);
      return new Disposable();
    },
    // The shape `createTreeView` returns: a disposable with a header a provider may set.
    createTreeView: (id, options) => {
      record.trees.push([id, options.treeDataProvider]);
      return { description: "", dispose() {} };
    },
    createWebviewPanel: () => ({
      webview: {
        html: "",
        postMessage: async () => true,
        onDidReceiveMessage: () => new Disposable(),
      },
      onDidDispose: () => new Disposable(),
      reveal() {},
      dispose() {},
    }),
    showErrorMessage: async () => {},
  },
  commands: {
    registerCommand: (id) => {
      record.commands.push(id);
      return new Disposable();
    },
    executeCommand: async () => {},
  },
  debug: {
    registerDebugConfigurationProvider: (type) => {
      record.configs.push(type);
      return new Disposable();
    },
    registerDebugAdapterDescriptorFactory: (type, factory) => {
      record.factories.push([type, factory]);
      return new Disposable();
    },
    startDebugging: async () => true,
    onDidStartDebugSession: () => new Disposable(),
    onDidTerminateDebugSession: () => new Disposable(),
  },
  workspace: { workspaceFolders: [{ uri: { fsPath: process.env.CRAWDAD_ROOT } }] },
  env: { clipboard: { writeText: async () => {} } },
};
