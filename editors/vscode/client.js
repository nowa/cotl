// The client of `cotl lsp` for VS Code. It starts the server, tells it of the files of
// cotl that are open, and carries what the editor asks to it and what it answers back.
//
// The part of the Language Server Protocol that the server speaks is written here, on
// what Node has: the extension depends on no package.
'use strict';

const { spawn } = require('node:child_process');

// How often the server may end by itself within WINDOW and be started again.
const AGAIN = 4;
const WINDOW = 3 * 60 * 1000;
// How long the server has to end when it is asked to, in milliseconds.
const LEAVE = 2000;

/** A server's process, and the messages over its pipes. */
class Server {
  /**
   * @param {string} program  the tool
   * @param {(method: string, params: any) => void} told  takes what the server tells
   * @param {(line: string) => void} log  takes what it writes beside the protocol
   * @param {(how: string, started: boolean) => void} ended  is told once, when the
   *   process is gone or could not be started, and which of the two it is
   */
  constructor(program, told, log, ended) {
    this.told = told;
    this.waiting = new Map();
    this.number = 0;
    this.held = Buffer.alloc(0);
    this.gone = false;
    this.asked = false; // whether the client asked it to end
    this.last = undefined; // the wait for its end, once it was sent a signal
    // The server is started where the editor runs, and not in the folder that is
    // open: it names every file by its whole path, and a folder is not searched
    // for the program.
    this.process = spawn(program, ['lsp'], { stdio: ['pipe', 'pipe', 'pipe'] });
    let started = false;
    this.over = new Promise((resolve) => { this.left = resolve; });
    this.lost = (how) => {
      if (this.gone) return;
      this.gone = true;
      clearTimeout(this.last);
      for (const { reject } of this.waiting.values()) reject(new Error(how));
      this.waiting.clear();
      ended(how, started);
      this.left();
    };
    this.process.once('spawn', () => { started = true; });
    // Before the process has started, an error says that it could not be. After
    // that, an error says that a signal did not reach it: the process is still
    // there, and its end is told when it comes.
    this.process.on('error', (error) => {
      if (started) log(`a signal did not reach the server: ${error.message}`);
      else this.lost(`it could not be started: ${error.message}`);
    });
    this.process.on('exit', (status, signal) =>
      this.lost(signal ? `it was ended by ${signal}` : `it ended with the status ${status}`));
    // A pipe that the server closed gives an error to who writes, and one that
    // fails says no more than the end of the process does: the end says the rest.
    for (const pipe of [this.process.stdin, this.process.stdout, this.process.stderr]) {
      pipe.on('error', () => {});
    }
    this.process.stdout.on('data', (bytes) => this.read(bytes));
    let line = '';
    this.process.stderr.setEncoding('utf8');
    this.process.stderr.on('data', (text) => {
      const lines = (line + text).split('\n');
      line = lines.pop();
      lines.forEach(log);
    });
    // The last line of what it wrote may have no end of a line.
    this.process.stderr.on('end', () => {
      if (line) log(line);
      line = '';
    });
  }

  read(bytes) {
    // What a server that is ended still writes is not read, and not held.
    if (this.last) return;
    this.held = Buffer.concat([this.held, bytes]);
    for (;;) {
      const head = this.held.indexOf('\r\n\r\n');
      if (head < 0) return;
      const length = /^content-length:\s*(\d+)\s*$/im.exec(this.held.toString('latin1', 0, head));
      if (!length) {
        // No message can be told from the next after this: the server is ended.
        this.end();
        return;
      }
      const end = head + 4 + Number(length[1]);
      if (this.held.length < end) return;
      const body = this.held.toString('utf8', head + 4, end);
      this.held = this.held.subarray(end);
      let message;
      try {
        message = JSON.parse(body);
      } catch {
        this.end();
        return;
      }
      this.take(message);
      if (this.last) return;
    }
  }

  take(message) {
    // A message is an object. What else a server sends is of no protocol that the
    // client reads: the server is ended, as one that sends what is no JSON.
    if (message === null || typeof message !== 'object') {
      this.end();
      return;
    }
    if (typeof message.method === 'string') {
      if (message.id === undefined) {
        this.told(message.method, message.params);
      } else {
        // The server asks nothing that this client answers.
        const error = { code: -32601, message: 'the client does not answer it' };
        this.write({ jsonrpc: '2.0', id: message.id, error });
      }
      return;
    }
    const waiting = this.waiting.get(message.id);
    if (!waiting) return;
    this.waiting.delete(message.id);
    if (message.error) waiting.reject(new Error(String(message.error.message)));
    else waiting.resolve(message.result);
  }

  write(message) {
    if (this.gone) return;
    const body = Buffer.from(JSON.stringify(message), 'utf8');
    this.process.stdin.write(`Content-Length: ${body.length}\r\n\r\n`);
    this.process.stdin.write(body);
  }

  tell(method, params) {
    this.write({ jsonrpc: '2.0', method, params });
  }

  /** The result of a request. It fails where the server says so, or is gone. */
  request(method, params) {
    if (this.gone) return Promise.reject(new Error('the server is gone'));
    this.number += 1;
    const id = this.number;
    return new Promise((resolve, reject) => {
      this.waiting.set(id, { resolve, reject });
      this.write({ jsonrpc: '2.0', id, method, params });
    });
  }

  /**
   * Ends the server, and where it has not left by then, ends it with the signal that
   * no process refuses.
   */
  end() {
    if (this.gone || this.last) return;
    this.last = setTimeout(() => {
      // One that no signal reaches is not waited for.
      if (!this.process.kill('SIGKILL')) this.lost('no signal reaches it');
    }, LEAVE);
    this.held = Buffer.alloc(0);
    this.process.kill();
  }

  /** Asks the server to end, and ends it where it does not. Done when it is gone. */
  leave() {
    this.asked = true;
    if (this.gone) return this.over;
    const late = setTimeout(() => this.end(), LEAVE);
    this.request('shutdown', null).then(() => this.tell('exit', null), () => {});
    return this.over.then(() => clearTimeout(late));
  }
}

/**
 * Starts the client: `vscode` is the editor's interface, `context` what it gives an
 * extension that is started. The result is told to end at `deactivate`.
 */
function start(vscode, context) {
  // The documents that the client takes: the files, and the documents that have
  // no file yet. The editor has others of the language, as the two sides of a
  // comparison are, and the server could read nothing around one of those.
  const selector = [{ language: 'cotl', scheme: 'file' }, { language: 'cotl', scheme: 'untitled' }];
  const output = vscode.window.createOutputChannel('cotl');
  const diagnostics = vscode.languages.createDiagnosticCollection('cotl');
  context.subscriptions.push(output, diagnostics);

  /** @type {Server|undefined} */
  let server;
  // What the server said that it can do, once it has said it: the requests wait on it.
  let ready = Promise.resolve(undefined);
  // The parts of the editor that are given once the server has said what it can do.
  let provided = [];
  // When the server ended by itself of late.
  let ends = [];
  // The documents that the server was told are open, by their URI.
  const open = new Set();
  // The version of each document that its tokens were last given for.
  const coloured = new Map();
  // Tells the editor that tokens which it has are not the document's any more.
  const stale = new vscode.EventEmitter();
  context.subscriptions.push(stale);

  const ours = (document) => selector.some((one) => (
    one.language === document.languageId && one.scheme === document.uri.scheme));
  const named = (document) => ({ uri: document.uri.toString() });
  const position = (at) => ({ line: at.line, character: at.character });
  const span = (range) => ({ start: position(range.start), end: position(range.end) });
  const range = (given) => new vscode.Range(
    given.start.line, given.start.character, given.end.line, given.end.character);
  const place = (given) => new vscode.Location(vscode.Uri.parse(given.uri), range(given.range));
  const folder = (given) => ({ uri: given.uri.toString(), name: given.name });

  function diagnostic(given) {
    // The protocol counts the four severities from 1, and the editor from 0.
    const made = new vscode.Diagnostic(range(given.range), given.message, given.severity - 1);
    made.code = given.code;
    made.source = given.source;
    return made;
  }

  function told(method, params) {
    if (method === 'window/showMessage') {
      // The protocol counts an error as 1 and a warning as 2.
      const show = [vscode.window.showErrorMessage, vscode.window.showWarningMessage];
      (show[params.type - 1] || vscode.window.showInformationMessage)(params.message);
      return;
    }
    if (method !== 'textDocument/publishDiagnostics') return;
    const document = vscode.workspace.textDocuments.find(
      (document) => document.uri.toString() === params.uri);
    // Findings of a text that the document has left behind are not shown over the new.
    if (!document || !open.has(params.uri)) return;
    if (typeof params.version === 'number' && params.version !== document.version) return;
    diagnostics.set(document.uri, params.diagnostics.map(diagnostic));
    // The editor asks for tokens anew when a document changes. Findings that come for
    // a version whose tokens were given already come because a file that it uses
    // changed, and what its names are may have changed with it.
    if (coloured.get(params.uri) === document.version) stale.fire();
  }

  function opened(document) {
    if (!server || !ours(document) || open.has(document.uri.toString())) return;
    open.add(document.uri.toString());
    const textDocument = {
      uri: document.uri.toString(),
      languageId: 'cotl',
      version: document.version,
      text: document.getText(),
    };
    server.tell('textDocument/didOpen', { textDocument });
  }

  function changed(event) {
    const document = event.document;
    // The editor tells of a document that was saved in the same way, with no change.
    if (!server || event.contentChanges.length === 0 || !open.has(document.uri.toString())) return;
    server.tell('textDocument/didChange', {
      textDocument: { uri: document.uri.toString(), version: document.version },
      // The server takes a document whole.
      contentChanges: [{ text: document.getText() }],
    });
  }

  function closed(document) {
    coloured.delete(document.uri.toString());
    if (!open.delete(document.uri.toString())) return;
    diagnostics.delete(document.uri);
    if (server) server.tell('textDocument/didClose', { textDocument: named(document) });
  }

  /**
   * What the server answers to a request about an open document, or nothing. Where
   * the server says why it does not do what is asked, `loud` hands that on to the
   * editor, which shows it.
   */
  async function asked(method, document, params, token, loud) {
    if (!(await ready) || !server || !open.has(document.uri.toString())) return undefined;
    try {
      const result = await server.request(method, { textDocument: named(document), ...params });
      return token && token.isCancellationRequested ? undefined : result;
    } catch (error) {
      if (loud) throw error;
      output.appendLine(`${method}: ${error.message}`);
      return undefined;
    }
  }

  function provide(can) {
    const languages = vscode.languages;
    if (can.semanticTokensProvider) {
      const { tokenTypes, tokenModifiers } = can.semanticTokensProvider.legend;
      const legend = new vscode.SemanticTokensLegend(tokenTypes, tokenModifiers);
      provided.push(languages.registerDocumentSemanticTokensProvider(selector, {
        onDidChangeSemanticTokens: stale.event,
        async provideDocumentSemanticTokens(document, token) {
          const version = document.version;
          const result = await asked('textDocument/semanticTokens/full', document, {}, token);
          if (!result) return undefined;
          coloured.set(document.uri.toString(), version);
          return new vscode.SemanticTokens(Uint32Array.from(result.data));
        },
      }, legend));
    }
    if (can.hoverProvider) {
      provided.push(languages.registerHoverProvider(selector, {
        async provideHover(document, at, token) {
          const params = { position: position(at) };
          const result = await asked('textDocument/hover', document, params, token);
          if (!result) return undefined;
          return new vscode.Hover(new vscode.MarkdownString(result.contents.value), range(result.range));
        },
      }));
    }
    if (can.completionProvider) {
      const characters = can.completionProvider.triggerCharacters || [];
      provided.push(languages.registerCompletionItemProvider(selector, {
        async provideCompletionItems(document, at, token) {
          const params = { position: position(at) };
          const result = await asked('textDocument/completion', document, params, token);
          return (result || []).map((given) => {
            // The protocol counts the kinds from 1, and the editor from 0.
            const item = new vscode.CompletionItem(given.label, given.kind - 1);
            item.detail = given.detail;
            return item;
          });
        },
      }, ...characters));
    }
    if (can.codeActionProvider) {
      const kinds = { providedCodeActionKinds: [vscode.CodeActionKind.QuickFix] };
      provided.push(languages.registerCodeActionsProvider(selector, {
        async provideCodeActions(document, asked_, _context, token) {
          const params = { range: span(asked_), context: { diagnostics: [] } };
          const result = await asked('textDocument/codeAction', document, params, token);
          return (result || []).map((given) => {
            const action = new vscode.CodeAction(given.title, vscode.CodeActionKind.QuickFix);
            action.diagnostics = (given.diagnostics || []).map(diagnostic);
            action.isPreferred = given.isPreferred === true;
            action.edit = new vscode.WorkspaceEdit();
            for (const edit of given.edit.changes[document.uri.toString()] || []) {
              action.edit.replace(document.uri, range(edit.range), edit.newText);
            }
            return action;
          });
        },
      }, kinds));
    }
  }

  /** What the server can do with the names that a file gives. */
  function provideNames(can) {
    const languages = vscode.languages;
    if (can.definitionProvider) {
      provided.push(languages.registerDefinitionProvider(selector, {
        async provideDefinition(document, at, token) {
          const params = { position: position(at) };
          const result = await asked('textDocument/definition', document, params, token);
          return result ? place(result) : undefined;
        },
      }));
    }
    if (can.referencesProvider) {
      provided.push(languages.registerReferenceProvider(selector, {
        async provideReferences(document, at, context, token) {
          const declared = { includeDeclaration: context.includeDeclaration === true };
          const params = { position: position(at), context: declared };
          const result = await asked('textDocument/references', document, params, token);
          return (result || []).map(place);
        },
      }));
    }
    if (can.renameProvider) {
      provided.push(languages.registerRenameProvider(selector, {
        async prepareRename(document, at, token) {
          const params = { position: position(at) };
          const result = await asked('textDocument/prepareRename', document, params, token);
          // The editor shows why nothing is asked for a new name.
          if (!result) throw new Error('No name that a file gives stands here.');
          return { range: range(result.range), placeholder: result.placeholder };
        },
        async provideRenameEdits(document, at, name, token) {
          const params = { position: position(at), newName: name };
          const result = await asked('textDocument/rename', document, params, token, true);
          if (!result) return undefined;
          const edit = new vscode.WorkspaceEdit();
          for (const [uri, edits] of Object.entries(result.changes || {})) {
            for (const one of edits) edit.replace(vscode.Uri.parse(uri), range(one.range), one.newText);
          }
          return edit;
        },
      }));
    }
    if (can.documentFormattingProvider) {
      provided.push(languages.registerDocumentFormattingEditProvider(selector, {
        // The layout is one. What the editor is set to for tabs and for spaces is
        // sent as the protocol asks, and the server does not read it.
        async provideDocumentFormattingEdits(document, options, token) {
          const params = { options: { tabSize: options.tabSize, insertSpaces: options.insertSpaces } };
          const result = await asked('textDocument/formatting', document, params, token, true);
          return (result || []).map((one) => new vscode.TextEdit(range(one.range), one.newText));
        },
      }));
    }
  }

  function withdraw() {
    for (const one of provided) one.dispose();
    provided = [];
    open.clear();
    coloured.clear();
    diagnostics.clear();
  }

  function begin() {
    // A setting that is no text names no program: the name of the tool stands for it.
    const set = vscode.workspace.getConfiguration('cotl').get('path');
    const program = typeof set === 'string' && set !== '' ? set : 'cotl';
    const log = (line) => output.appendLine(line);
    // A program that is not there is not there the next time either: it is said
    // once, and not tried again.
    const notStarted = (how) => {
      output.appendLine(`${program} lsp: ${how}`);
      vscode.window.showErrorMessage(
        `cotl: the program \`${program}\` could not be started. The setting \`cotl.path\` names it.`);
    };
    let mine;
    try {
      mine = new Server(program, told, log, (how, started) => {
        if (server !== mine) return;
        server = undefined;
        withdraw();
        if (mine.asked) return;
        if (!started) {
          notStarted(how);
          return;
        }
        output.appendLine(`${program} lsp: ${how}`);
        const now = Date.now();
        ends = ends.filter((time) => now - time < WINDOW);
        if (ends.length >= AGAIN) {
          vscode.window.showErrorMessage(
            'cotl: the server ended again and again, and is not started any more. '
            + 'The output of cotl has what it wrote; the command "cotl: Restart the server" starts it.');
        } else {
          ends.push(now);
          begin();
        }
      });
    } catch (error) {
      // A name that no program can have, as one with the character U+0000 in it, is
      // refused before anything is started.
      notStarted(`it could not be started: ${error.message}`);
      ready = Promise.resolve(undefined);
      return ready;
    }
    server = mine;
    const capabilities = {
      general: { positionEncodings: ['utf-16'] },
      textDocument: {
        publishDiagnostics: { versionSupport: true },
        hover: { contentFormat: ['markdown', 'plaintext'] },
        semanticTokens: { requests: { full: true }, formats: ['relative'] },
        rename: { prepareSupport: true },
      },
      workspace: { workspaceFolders: true },
    };
    // The folders that are open: the server looks in them for the files that name
    // what another file gives.
    const workspaceFolders = (vscode.workspace.workspaceFolders || []).map(folder);
    const params = { processId: process.pid, rootUri: null, workspaceFolders, capabilities };
    ready = mine.request('initialize', params).then((result) => {
      mine.tell('initialized', {});
      if (server !== mine) return undefined;
      provide(result.capabilities);
      provideNames(result.capabilities);
      vscode.workspace.textDocuments.forEach(opened);
      return result.capabilities;
    }, () => undefined);
    return ready;
  }

  // One change of the server at a time. A restart that is asked for while another
  // is under way waits for it: it would else start a server that the first restart
  // then forgets, and that runs on with nothing to end it. A change that failed
  // does not hold the next one back.
  let turn = Promise.resolve();
  // Whether the client was told to end: no server is started after that.
  let stopped = false;
  function inTurn(change) {
    turn = turn.then(change, change);
    return turn;
  }

  async function again() {
    await inTurn(async () => {
      const old = server;
      server = undefined;
      withdraw();
      ends = [];
      if (old) await old.leave();
      // The client may have been told to end, before this or while the server left.
      if (!stopped) begin();
    });
    await ready;
  }

  context.subscriptions.push(
    // By the time that the server has started, the document may be closed again.
    vscode.workspace.onDidOpenTextDocument((document) => ready.then(() => {
      if (!document.isClosed) opened(document);
    })),
    vscode.workspace.onDidChangeTextDocument(changed),
    vscode.workspace.onDidCloseTextDocument(closed),
    vscode.workspace.onDidChangeWorkspaceFolders((event) => ready.then(() => {
      if (!server) return;
      const changed = { added: event.added.map(folder), removed: event.removed.map(folder) };
      server.tell('workspace/didChangeWorkspaceFolders', { event: changed });
    })),
    vscode.workspace.onDidChangeConfiguration((event) => {
      if (event.affectsConfiguration('cotl.path')) again();
    }),
    vscode.commands.registerCommand('cotl.restart', again),
  );
  begin();

  return {
    /** Ends the server, and starts none after it. Done when its process is gone. */
    stop() {
      stopped = true;
      return inTurn(async () => {
        const old = server;
        server = undefined;
        withdraw();
        if (old) await old.leave();
      });
    },
    /** The server's process and its number, where one runs. For tests. */
    process: () => (server ? server.process : undefined),
    pid: () => (server ? server.process.pid : undefined),
  };
}

module.exports = { start };
