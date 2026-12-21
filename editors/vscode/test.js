// The test of the client: the client runs under Node with a stand-in for the editor's
// interface, and speaks with the real server.
//
//   node test.js PATH-OF-COTL
//
// The stand-in has what the client uses of `vscode`, with the names and the shapes of
// the interface's declarations, and keeps what the client hands to it.
'use strict';

const assert = require('node:assert/strict');
const path = require('node:path');
const os = require('node:os');
const fs = require('node:fs');
const { start } = require('./client');

const tool = path.resolve(process.argv[2]);
const folder = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), 'cotl-vscode-')));

/** What stands in for the editor. */
function editor(program) {
  const listeners = { open: [], change: [], close: [], configuration: [], folders: [] };
  const listen = (kind) => (listener) => {
    listeners[kind].push(listener);
    return { dispose() { listeners[kind].splice(listeners[kind].indexOf(listener), 1); } };
  };
  const kept = {
    listeners,
    program,
    documents: [],
    shown: new Map(), // the diagnostics of a document, by its URI
    history: [], // every time that diagnostics were handed over: the URI and the messages
    providers: {},
    errors: [],
    warnings: [],
    lines: [],
    commands: {},
    folders: undefined, // the folders that are open, as the editor names them
  };
  class Position {
    constructor(line, character) { this.line = line; this.character = character; }
  }
  class Range {
    constructor(startLine, startCharacter, endLine, endCharacter) {
      this.start = new Position(startLine, startCharacter);
      this.end = new Position(endLine, endCharacter);
    }
  }
  class Diagnostic {
    constructor(range, message, severity) {
      this.range = range; this.message = message; this.severity = severity;
    }
  }
  class WorkspaceEdit {
    constructor() { this.replaced = []; }
    replace(uri, range, text) { this.replaced.push({ uri, range, text }); }
  }
  class CodeAction {
    constructor(title, kind) { this.title = title; this.kind = kind; }
  }
  class TextEdit {
    constructor(range, newText) { this.range = range; this.newText = newText; }
  }
  class Location {
    constructor(uri, range) { this.uri = uri; this.range = range; }
  }
  class MarkdownString {
    constructor(value) { this.value = value; }
  }
  class Hover {
    constructor(contents, range) { this.contents = contents; this.range = range; }
  }
  class CompletionItem {
    constructor(label, kind) { this.label = label; this.kind = kind; }
  }
  class SemanticTokensLegend {
    constructor(tokenTypes, tokenModifiers) {
      this.tokenTypes = tokenTypes; this.tokenModifiers = tokenModifiers;
    }
  }
  class SemanticTokens {
    constructor(data) { this.data = data; }
  }
  class EventEmitter {
    constructor() {
      this.listeners = [];
      this.event = (listener) => {
        this.listeners.push(listener);
        return { dispose: () => this.listeners.splice(this.listeners.indexOf(listener), 1) };
      };
    }
    fire(data) { this.listeners.forEach((listener) => listener(data)); }
    dispose() { this.listeners = []; }
  }
  const provider = (name) => (selector, given, ...rest) => {
    assert.deepEqual(selector, [
      { language: 'cotl', scheme: 'file' }, { language: 'cotl', scheme: 'untitled' }]);
    kept.providers[name] = { given, rest };
    return { dispose() { delete kept.providers[name]; } };
  };
  kept.vscode = {
    Position, Range, Diagnostic, WorkspaceEdit, CodeAction, TextEdit, MarkdownString, Hover,
    CompletionItem, SemanticTokensLegend, SemanticTokens, EventEmitter, Location,
    Uri: { parse: (text) => ({ scheme: text.split(':')[0], toString: () => text }) },
    DiagnosticSeverity: { Error: 0, Warning: 1, Information: 2, Hint: 3 },
    CompletionItemKind: { Method: 1, Function: 2, Variable: 5, Keyword: 13 },
    CodeActionKind: { QuickFix: 'quickfix' },
    workspace: {
      get textDocuments() { return kept.documents; },
      get workspaceFolders() { return kept.folders; },
      onDidChangeWorkspaceFolders: listen('folders'),
      getConfiguration(section) {
        assert.equal(section, 'cotl');
        return { get: (name) => (name === 'path' ? kept.program : undefined) };
      },
      onDidOpenTextDocument: listen('open'),
      onDidChangeTextDocument: listen('change'),
      onDidCloseTextDocument: listen('close'),
      onDidChangeConfiguration: listen('configuration'),
    },
    languages: {
      createDiagnosticCollection(name) {
        assert.equal(name, 'cotl');
        return {
          set(uri, diagnostics) {
            kept.shown.set(uri.toString(), diagnostics);
            kept.history.push([uri.toString(), diagnostics.map((one) => one.message)]);
            kept.wake();
          },
          delete(uri) { kept.shown.delete(uri.toString()); },
          clear() { kept.shown.clear(); },
          dispose() {},
        };
      },
      registerDocumentSemanticTokensProvider: provider('tokens'),
      registerHoverProvider: provider('hover'),
      registerCompletionItemProvider: provider('completion'),
      registerCodeActionsProvider: provider('actions'),
      registerDefinitionProvider: provider('definition'),
      registerReferenceProvider: provider('references'),
      registerRenameProvider: provider('rename'),
      registerDocumentFormattingEditProvider: provider('layout'),
    },
    window: {
      createOutputChannel(name) {
        assert.equal(name, 'cotl');
        return { appendLine(line) { kept.lines.push(line); }, dispose() {} };
      },
      showErrorMessage(message) { kept.errors.push(message); kept.wake(); },
      showWarningMessage(message) { kept.warnings.push(message); kept.wake(); },
      showInformationMessage(message) { kept.lines.push(message); kept.wake(); },
    },
    commands: {
      registerCommand(name, run) { kept.commands[name] = run; return { dispose() {} }; },
    },
  };
  // What a test waits on: the next time that the client hands something over.
  let woken = [];
  kept.wake = () => { const all = woken; woken = []; all.forEach((wake) => wake()); };
  kept.until = async (holds, what) => {
    const end = Date.now() + 20000;
    while (!holds()) {
      if (Date.now() > end) throw new Error(`not in 20 s: ${what}`);
      await new Promise((resolve) => { woken.push(resolve); setTimeout(resolve, 50); });
    }
  };
  return kept;
}

/** A document of the stand-in. */
function document(kept, name, text, languageId = 'cotl', scheme = 'file') {
  const file = path.join(folder, name);
  const made = {
    uri: { scheme, fsPath: file, toString: () => `${scheme}://${file}` },
    languageId,
    version: 1,
    text,
    getText() { return this.text; },
  };
  kept.documents.push(made);
  kept.listeners.open.forEach((listener) => listener(made));
  return made;
}

function change(kept, made, text) {
  made.text = text;
  made.version += 1;
  kept.listeners.change.forEach((listener) => listener({ document: made, contentChanges: [{ text }] }));
}

const WRONG = 'action main(a) {\n  if a && true { out.print "x" }\n}\n';
const RIGHT = 'action main(a) {\n  if a and true { out.print "x" }\n}\n';
const token = { isCancellationRequested: false };

// A server that says, of a document that is opened, findings of a version before
// its own and then findings of its own.
const BEHIND = `
let held = Buffer.alloc(0);
const say = (message) => {
  const body = Buffer.from(JSON.stringify({ jsonrpc: '2.0', ...message }));
  process.stdout.write('Content-Length: ' + body.length + '\\r\\n\\r\\n');
  process.stdout.write(body);
};
const found = (uri, version, message) => say({
  method: 'textDocument/publishDiagnostics',
  params: {
    uri,
    version,
    diagnostics: [{
      range: { start: { line: 0, character: 0 }, end: { line: 0, character: 1 } },
      severity: 1,
      message,
    }],
  },
});
process.stdin.on('data', (bytes) => {
  held = Buffer.concat([held, bytes]);
  for (;;) {
    const head = held.indexOf('\\r\\n\\r\\n');
    if (head < 0) return;
    const end = head + 4 + Number(/Content-Length: (\\d+)/.exec(held.toString('latin1', 0, head))[1]);
    if (held.length < end) return;
    const message = JSON.parse(held.toString('utf8', head + 4, end));
    held = held.subarray(end);
    if (message.method === 'initialize') say({ id: message.id, result: { capabilities: {} } });
    if (message.method === 'shutdown') say({ id: message.id, result: null });
    if (message.method === 'exit') process.exit(0);
    if (message.method === 'textDocument/didOpen') {
      const { uri, version } = message.params.textDocument;
      found(uri, version - 1, 'of a version before');
      say({ method: 'window/showMessage', params: { type: 2, message: 'a warning' } });
      found(uri, version, 'of this version');
    }
  }
});
`;

async function main() {
  // A document that is open before the client starts, with an error, in an editor
  // that has the folder of the test open.
  const kept = editor(tool);
  const opened = { uri: { toString: () => `file://${folder}` }, name: 'the folder' };
  kept.folders = [opened];
  const first = document(kept, 'a.cotl', WRONG);
  const other = document(kept, 'notes.txt', 'a && b', 'plaintext');
  const side = document(kept, 'a.cotl', WRONG, 'cotl', 'git');
  const client = start(kept.vscode, { subscriptions: [] });
  await kept.until(() => kept.shown.has(first.uri.toString()), 'the diagnostics of the open document');
  let shown = kept.shown.get(first.uri.toString());
  assert.equal(shown.length, 1);
  assert.equal(shown[0].message, '`&&` is `and`');
  assert.equal(shown[0].severity, kept.vscode.DiagnosticSeverity.Error);
  assert.equal(shown[0].code, 'syntax');
  assert.equal(shown[0].source, 'cotl');
  assert.deepEqual(shown[0].range, new kept.vscode.Range(1, 7, 1, 9));
  // A document of another language is not the server's, and neither is one of the
  // language that is no file, as the other side of a comparison is.
  assert.equal(kept.shown.has(other.uri.toString()), false);
  assert.equal(kept.shown.has(side.uri.toString()), false);

  // The server said what it can do, and each part was given to the editor.
  assert.deepEqual(Object.keys(kept.providers).sort(), [
    'actions', 'completion', 'definition', 'hover', 'layout', 'references', 'rename', 'tokens']);
  assert.deepEqual(kept.providers.completion.rest, ['.']);
  const legend = kept.providers.tokens.rest[0];
  assert.ok(legend.tokenTypes.includes('keyword') && legend.tokenTypes.includes('variable'));

  // The fix of the finding, as an edit of the document.
  const actions = await kept.providers.actions.given.provideCodeActions(first, shown[0].range, {}, token);
  assert.equal(actions.length, 1);
  assert.equal(actions[0].title, 'fix: and');
  assert.equal(actions[0].kind, 'quickfix');
  assert.equal(actions[0].isPreferred, true);
  assert.equal(actions[0].diagnostics[0].message, '`&&` is `and`');
  assert.deepEqual(actions[0].edit.replaced, [{ uri: first.uri, range: new kept.vscode.Range(1, 7, 1, 9), text: 'and' }]);

  // The fix put in: the diagnostics of the new version are none.
  change(kept, first, RIGHT);
  await kept.until(() => kept.shown.get(first.uri.toString()).length === 0, 'no diagnostics after the fix');

  // Tokens, in fives, with the types of the legend.
  const tokens = await kept.providers.tokens.given.provideDocumentSemanticTokens(first, token);
  assert.ok(tokens.data instanceof Uint32Array && tokens.data.length > 0 && tokens.data.length % 5 === 0);
  for (let at = 3; at < tokens.data.length; at += 5) assert.ok(tokens.data[at] < legend.tokenTypes.length);

  // What a name of the host does, and the names after `out.`.
  const hover = await kept.providers.hover.given.provideHover(first, new kept.vscode.Position(1, 24), token);
  assert.match(hover.contents.value, /print/);
  assert.deepEqual(hover.range, new kept.vscode.Range(1, 18, 1, 27));
  const offers = await kept.providers.completion.given.provideCompletionItems(
    first, new kept.vscode.Position(1, 24), token);
  const print = offers.find((offer) => offer.label === 'print');
  assert.ok(print, 'the names after `out.` have `print`');
  assert.equal(print.kind, kept.vscode.CompletionItemKind.Method);

  // A file that the document uses changes: the document is read again, its
  // diagnostics come for the version that it has, and the editor is told that the
  // tokens which it has are stale. A change of the document itself tells nothing:
  // the editor asks by itself then.
  let stale = 0;
  kept.providers.tokens.given.onDidChangeSemanticTokens(() => { stale += 1; });
  const lib = document(kept, 'lib.cotl', 'let size = 1\n');
  await kept.until(() => kept.shown.has(lib.uri.toString()), 'the diagnostics of the file that is used');
  const user = document(kept, 'user.cotl', 'use "lib.cotl" as lib\nlet a = lib.more\n');
  await kept.until(() => (kept.shown.get(user.uri.toString()) || []).length === 1, 'the finding of the name that is not there');
  await kept.providers.tokens.given.provideDocumentSemanticTokens(user, token);
  assert.equal(stale, 0);
  change(kept, lib, 'let size = 1\nlet more = 2\n');
  await kept.until(() => kept.shown.get(user.uri.toString()).length === 0, 'the name is there now');
  assert.equal(stale, 1);
  change(kept, user, 'use "lib.cotl" as lib\nlet a = lib.more + 1\n');
  await kept.until(() => stale === 1 && user.version === 2, 'nothing more');

  // A name that a file gives: where it is given, where it is used, and another name
  // for it. The file that is used is on the disk as the editor has it, and a file of
  // the open folder that no document is uses it too.
  fs.writeFileSync(path.join(folder, 'lib.cotl'), lib.text);
  fs.mkdirSync(path.join(folder, 'sub'));
  fs.writeFileSync(path.join(folder, 'sub', 'c.cotl'), 'use "../lib.cotl" as l\nlet c = l.more\n');
  const names = kept.providers;
  const at = new kept.vscode.Position(1, 14);
  const places = (found) => found.map((one) => [one.uri.toString(), one.range]);
  const given = await names.definition.given.provideDefinition(user, at, token);
  assert.deepEqual(places([given]), [[lib.uri.toString(), new kept.vscode.Range(1, 4, 1, 8)]]);
  assert.equal(await names.definition.given.provideDefinition(user, new kept.vscode.Position(0, 1), token), undefined);
  const everywhere = [
    [lib.uri.toString(), new kept.vscode.Range(1, 4, 1, 8)],
    [user.uri.toString(), new kept.vscode.Range(1, 12, 1, 16)],
    [`file://${folder}/sub/c.cotl`, new kept.vscode.Range(1, 10, 1, 14)],
  ];
  const declared = { includeDeclaration: true };
  assert.deepEqual(places(await names.references.given.provideReferences(user, at, declared, token)), everywhere);
  const used = await names.references.given.provideReferences(user, at, { includeDeclaration: false }, token);
  assert.deepEqual(places(used), everywhere.slice(1));
  assert.deepEqual(await names.rename.given.prepareRename(user, at, token), {
    range: new kept.vscode.Range(1, 12, 1, 16), placeholder: 'more' });
  await assert.rejects(
    names.rename.given.prepareRename(user, new kept.vscode.Position(0, 1), token), /No name that a file gives/);
  const renamed = await names.rename.given.provideRenameEdits(user, at, 'extra', token);
  assert.deepEqual(
    renamed.replaced.map((one) => [one.uri.toString(), one.range, one.text]),
    everywhere.map(([uri, range]) => [uri, range, 'extra']));
  // A name with which the file would read in another way: the server says why, and
  // the editor is handed that to show.
  await assert.rejects(names.rename.given.provideRenameEdits(user, at, 'size', token), /`size` is given twice/);
  // A folder that is open no longer is not looked through.
  kept.listeners.folders.forEach((listener) => listener({ added: [], removed: [opened] }));
  const fewer = await names.references.given.provideReferences(user, at, declared, token);
  assert.deepEqual(places(fewer), everywhere.slice(0, 2));
  kept.listeners.folders.forEach((listener) => listener({ added: [opened], removed: [] }));
  const again = await names.references.given.provideReferences(user, at, declared, token);
  assert.deepEqual(places(again), everywhere);

  // The layout of a document: the lines that change, as one edit, whatever the editor
  // is set to for tabs. A document that is in the layout, and one that the grammar
  // refuses, has no edit.
  const tabs = { tabSize: 8, insertSpaces: false };
  const loose = document(kept, 'loose.cotl', 'let a = 1\nlet   b = [\n1,\n\t2]\nlet c = 3\n');
  await kept.until(() => kept.shown.has(loose.uri.toString()), 'the diagnostics of the document to lay out');
  assert.deepEqual(await names.layout.given.provideDocumentFormattingEdits(loose, tabs, token), [
    new kept.vscode.TextEdit(new kept.vscode.Range(1, 0, 4, 0), 'let b = [\n  1,\n  2]\n')]);
  change(kept, loose, 'let a = 1\nlet b = [\n  1,\n  2]\nlet c = 3\n');
  assert.deepEqual(await names.layout.given.provideDocumentFormattingEdits(loose, tabs, token), []);
  change(kept, loose, 'let   a = [1,\n');
  assert.deepEqual(await names.layout.given.provideDocumentFormattingEdits(loose, tabs, token), []);

  // An answer that comes after the editor took its question back is not given.
  const late = await kept.providers.hover.given.provideHover(
    first, new kept.vscode.Position(1, 24), { isCancellationRequested: true });
  assert.equal(late, undefined);

  // A document that is opened later, with characters of more than one byte: the
  // length of a message is counted in bytes. And one that is closed.
  const second = document(kept, 'b.cotl', `# 文档, naïve\n${WRONG}`);
  await kept.until(() => kept.shown.has(second.uri.toString()), 'the diagnostics of a document opened later');
  assert.deepEqual(kept.shown.get(second.uri.toString())[0].range, new kept.vscode.Range(2, 7, 2, 9));
  kept.documents.splice(kept.documents.indexOf(second), 1);
  kept.listeners.close.forEach((listener) => listener(second));
  assert.equal(kept.shown.has(second.uri.toString()), false);

  // A change of a document that the server does not hold is not sent, and a save,
  // which the editor tells as a change of nothing, neither.
  // The answer to a question comes after what the server says of every message
  // before it, so nothing more was handed over once it is here.
  change(kept, other, 'a || b');
  await kept.providers.hover.given.provideHover(first, new kept.vscode.Position(1, 24), token);
  const handed = kept.history.length;
  kept.listeners.change.forEach((listener) => listener({ document: first, contentChanges: [] }));
  await kept.providers.hover.given.provideHover(first, new kept.vscode.Position(1, 24), token);
  assert.equal(kept.history.length, handed);

  // The server is ended under the client: it is started again, and tells of the
  // documents again.
  change(kept, first, WRONG);
  await kept.until(() => kept.shown.get(first.uri.toString()).length === 1, 'the diagnostics before the end');
  const before = client.pid();
  // Through the handle of the child, which signals nothing but that child.
  client.process().kill('SIGKILL');
  await kept.until(() => client.pid() !== undefined && client.pid() !== before, 'a new server');
  await kept.until(() => (kept.shown.get(first.uri.toString()) || []).length === 1, 'the diagnostics again');
  assert.equal(kept.errors.length, 0);
  assert.ok(kept.lines.some((line) => line.includes('SIGKILL')), 'the output says how the server ended');

  // The command starts a server anew.
  const old = client.pid();
  await kept.commands['cotl.restart']();
  assert.notEqual(client.pid(), old);
  await kept.until(() => (kept.shown.get(first.uri.toString()) || []).length === 1, 'the diagnostics after the command');

  // Through all of this nothing was shown for the document that is no file.
  assert.ok(kept.history.every(([uri]) => uri !== side.uri.toString()));

  // The end: the server leaves by itself, with the status 0.
  const last = client.process();
  await client.stop();
  assert.equal(last.exitCode, 0);
  assert.equal(kept.shown.size, 0);
  assert.deepEqual(kept.providers, {});

  // A server that ends again and again is not started for ever.
  const failing = editor('/usr/bin/false');
  document(failing, 'a.cotl', WRONG);
  const failed = start(failing.vscode, { subscriptions: [] });
  await failing.until(() => failing.errors.length === 1, 'the word that the server is not started any more');
  assert.match(failing.errors[0], /again and again/);
  assert.equal(failing.lines.filter((line) => line.includes('ended with the status 1')).length, 5);
  assert.equal(failed.pid(), undefined);
  await failed.stop();

  // A program that is not there is said once, and not tried again.
  const absent = editor(path.join(folder, 'no-such-program'));
  document(absent, 'a.cotl', WRONG);
  const none = start(absent.vscode, { subscriptions: [] });
  await absent.until(() => absent.errors.length === 1, 'the word that the program is not there');
  assert.match(absent.errors[0], /could not be started/);
  assert.match(absent.errors[0], /cotl\.path/);
  // Asking where no server runs gives nothing, and does not fail.
  assert.equal(absent.providers.hover, undefined);
  await none.stop();

  // The setting names another program: the client goes over to it.
  const moved = editor(path.join(folder, 'no-such-program'));
  const third = document(moved, 'a.cotl', WRONG);
  const mover = start(moved.vscode, { subscriptions: [] });
  await moved.until(() => moved.errors.length === 1, 'the word that the program is not there');
  moved.program = tool;
  moved.listeners.configuration.forEach((listener) => listener({ affectsConfiguration: (name) => name === 'cotl.path' }));
  await moved.until(() => (moved.shown.get(third.uri.toString()) || []).length === 1, 'the diagnostics from the program named now');
  await mover.stop();

  // Findings of a version that the document does not have are not shown. The server
  // of this step is a stand-in that says such findings first, and can do nothing
  // else: no part of the editor is given.
  const behind = path.join(folder, 'behind');
  fs.writeFileSync(behind, `#!${process.execPath}\n${BEHIND}`, { mode: 0o755 });
  const late_ = editor(behind);
  const fourth = document(late_, 'a.cotl', RIGHT);
  const slow = start(late_.vscode, { subscriptions: [] });
  await late_.until(() => (late_.shown.get(fourth.uri.toString()) || []).length === 1, 'the findings of the version that the document has');
  assert.deepEqual(late_.history, [[fourth.uri.toString(), ['of this version']]]);
  assert.deepEqual(late_.providers, {});
  // What the server says to the person is shown.
  assert.deepEqual(late_.warnings, ['a warning']);
  const quiet = slow.process();
  await slow.stop();
  assert.equal(quiet.exitCode, 0);

  fs.rmSync(folder, { recursive: true });
  console.log('the client of VS Code: every step of the test passed');
}

main().catch((error) => {
  console.error(error);
  process.exit(1);
});
