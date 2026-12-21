// The test of the extension inside VS Code: the editor starts it in its extension
// host, in the place of the tests of an extension, with the `vscode` that an
// extension has.
//
//   code --extensions-dir=EXTENSIONS --extensionDevelopmentPath=OTHER \
//     --extensionTestsPath=EXTENSIONS/cotl/inside.js WORK
//
// `check.py` beside this folder starts it so, where a VS Code is named. The folder
// of this file has been copied into EXTENSIONS under the name `cotl`, as the README
// says a person does it, and the editor finds the extension there by itself. The
// editor takes tests only beside an extension that is being developed: OTHER is one
// that has a name and nothing else. WORK is a folder of files, and the environment
// has three names:
//
// - COTL_CHECK_OUT, the file that it writes a line into for each thing that the
//   editor does with the files of WORK. The check knows what each line is to be,
//   but for the first, which is the version of the editor.
// - COTL_CHECK_LIST, a file with the paths of texts, a line each, and
//   COTL_CHECK_SAID, the file that it writes into what the editor takes the bytes
//   of each text for, by the grammar of TextMate: a line with the path, and under
//   it a line for each run of bytes that a rule names, with where it begins, where
//   it ends and the name.
'use strict';

const vscode = require('vscode');
const fs = require('node:fs');
const path = require('node:path');

/** Waits until `done` gives a value, and gives it; ten seconds at most. */
async function until(what, done) {
  for (let round = 0; round < 200; round += 1) {
    const value = await done();
    if (value) { return value; }
    await new Promise((resolve) => setTimeout(resolve, 50));
  }
  throw new Error(`waited ten seconds for ${what}`);
}

/** The first line of what a hover shows that is no fence. */
function told(hovers) {
  for (const hover of hovers) {
    for (const content of hover.contents) {
      const value = typeof content === 'string' ? content : content.value;
      const line = value.split('\n').find((one) => !one.startsWith('```'));
      if (line !== undefined) { return line; }
    }
  }
  return 'nothing';
}

/** The servers that the extension host has started: the numbers of its child
 * processes whose command line ends with `lsp`, as Linux tells them. */
function servers() {
  const found = [];
  for (const task of fs.readdirSync('/proc/self/task')) {
    let children = '';
    try {
      children = fs.readFileSync(`/proc/self/task/${task}/children`, 'utf8');
    } catch {
      // A thread that has ended since.
    }
    for (const child of children.split(' ').filter(Boolean)) {
      let words = [];
      try {
        words = fs.readFileSync(`/proc/${child}/cmdline`, 'utf8').split('\0').filter(Boolean);
      } catch {
        // A process that has ended since.
      }
      if (words[words.length - 1] === 'lsp') { found.push(child); }
    }
  }
  return found;
}

/** What the editor does with the files of the folder: a line for each thing. */
async function kept(folder, say) {
  const open = async (name) => {
    const document = await vscode.workspace.openTextDocument(path.join(folder, name));
    await vscode.window.showTextDocument(document);
    return document;
  };
  say(`version: ${vscode.version}`);
  const ours = vscode.extensions.all.filter((one) => one.extensionPath === path.dirname(__filename));
  say(`extension: ${ours.map((one) => one.id).join(' ')}`);

  // The language of a file, by its name and by its first line.
  for (const name of ['items.cotl', 'script', 'other']) {
    say(`${name}: ${(await open(name)).languageId}`);
  }

  // The findings of a file come when it is opened.
  const wrong = await open('wrong.cotl');
  const found = await until('the findings', () => {
    const now = vscode.languages.getDiagnostics(wrong.uri);
    return now.length > 0 && now;
  });
  for (const one of found) {
    const code = typeof one.code === 'object' ? one.code.value : one.code;
    say(`diagnostic: ${vscode.DiagnosticSeverity[one.severity]} at ${one.range.start.line}:${one.range.start.character}, ${one.source} [${code}]: ${one.message.split('\n')[0]}`);
  }

  // The command that starts the server anew: another process, and its findings.
  // The editor tells of findings that went and came back within a moment as of one
  // change, so the processes are looked at.
  const old = servers();
  await vscode.commands.executeCommand('cotl.restart');
  await until('another server', () => {
    const now = servers();
    return now.length === 1 && !old.includes(now[0]);
  });
  await until('the findings of the new server', () => vscode.languages.getDiagnostics(wrong.uri).length > 0);
  say(`restart: ${old.length} server before, another one after, and its findings`);

  // What the server tells of a name, and what it offers after a dot.
  const at = wrong.positionAt(wrong.getText().indexOf('out.') + 'out.pr'.length);
  say(`hover: ${told(await vscode.commands.executeCommand('vscode.executeHoverProvider', wrong.uri, at))}`);
  const dot = wrong.positionAt(wrong.getText().indexOf('out.') + 'out.'.length);
  const offered = await vscode.commands.executeCommand('vscode.executeCompletionItemProvider', wrong.uri, dot);
  const labels = offered.items.map((item) => (typeof item.label === 'string' ? item.label : item.label.label));
  say(`completion: ${labels.sort().join(' ')}`);

  // The marks of the server, as the editor reads them.
  const legend = await vscode.commands.executeCommand('vscode.provideDocumentSemanticTokensLegend', wrong.uri);
  const tokens = await vscode.commands.executeCommand('vscode.provideDocumentSemanticTokens', wrong.uri);
  const marks = [];
  let line = 0;
  let character = 0;
  for (let index = 0; index < tokens.data.length; index += 5) {
    const [lines, characters, length, type] = tokens.data.slice(index, index + 4);
    line += lines;
    character = lines === 0 ? character + characters : characters;
    const text = wrong.getText(new vscode.Range(line, character, line, character + length));
    marks.push(`${text}=${legend.tokenTypes[type]}`);
  }
  say(`semantic tokens: ${marks.join(' ')}`);

  // The fix of the finding, put in: no finding is left.
  const whole = new vscode.Range(0, 0, wrong.lineCount, 0);
  const actions = await vscode.commands.executeCommand('vscode.executeCodeActionProvider', wrong.uri, whole);
  // The editor has actions of its own beside the ones of the server.
  const fixes = actions.filter((action) => action.kind.value === 'quickfix');
  say(`actions: ${fixes.map((action) => action.title).join('; ')}`);
  if (fixes.length > 0) {
    await vscode.workspace.applyEdit(fixes[0].edit);
  }
  say(`fixed: ${wrong.lineAt(1).text}`);
  await until('no finding after the fix', () => vscode.languages.getDiagnostics(wrong.uri).length === 0);
  say('diagnostics after the fix: 0');

  // A name that another file gives: where it is given, where it is used, and another
  // name for it, in both files.
  const user = await open('user.cotl');
  const name = user.positionAt(user.getText().indexOf('double') + 2);
  const where = (uri, range) => `${path.basename(uri.fsPath)} ${range.start.line}:${range.start.character}`;
  const given = await until('where the name is given', async () => {
    const now = await vscode.commands.executeCommand('vscode.executeDefinitionProvider', user.uri, name);
    return now.length > 0 && now;
  });
  // The editor hands a place over as a location, or as a link to one.
  say(`given: ${given.map((one) => where(one.targetUri || one.uri, one.targetRange || one.range)).join(', ')}`);
  const uses = await vscode.commands.executeCommand('vscode.executeReferenceProvider', user.uri, name);
  say(`uses: ${uses.map((one) => where(one.uri, one.range)).sort().join(', ')}`);
  const renamed = (to) => vscode.commands.executeCommand('vscode.executeDocumentRenameProvider', user.uri, name, to);
  try {
    await renamed('size');
    say('refused: nothing');
  } catch (error) {
    say(`refused: ${error.message}`);
  }
  await vscode.workspace.applyEdit(await renamed('twice'));
  const lib = await vscode.workspace.openTextDocument(path.join(folder, 'lib.cotl'));
  say(`renamed: ${lib.lineAt(1).text} | ${user.lineAt(1).text}`);
  for (const document of [lib, user]) {
    await vscode.window.showTextDocument(document);
    await vscode.commands.executeCommand('workbench.action.files.revert');
  }

  // A file that is not in the layout: the server lays it out, whatever the editor is
  // set to for tabs.
  const loose = await open('loose.cotl');
  const laid = await until('the layout of the file', async () => {
    const edits = await vscode.commands.executeCommand(
      'vscode.executeFormatDocumentProvider', loose.uri, { tabSize: 8, insertSpaces: false });
    return edits && edits.length > 0 && edits;
  });
  const layout = new vscode.WorkspaceEdit();
  for (const one of laid) layout.replace(loose.uri, one.range, one.newText);
  await vscode.workspace.applyEdit(layout);
  say(`laid out: ${loose.getText().split('\n').filter((line) => line).join(' | ')}`);
  await vscode.commands.executeCommand('workbench.action.files.revert');

  // How a comment is written, by the command of the editor.
  const items = await open('items.cotl');
  vscode.window.activeTextEditor.selection = new vscode.Selection(1, 0, 1, 0);
  const before = items.lineAt(1).text;
  await vscode.commands.executeCommand('editor.action.commentLine');
  await until('the comment', () => items.lineAt(1).text !== before);
  say(`comment: ${items.lineAt(1).text}`);
  await vscode.commands.executeCommand('editor.action.commentLine');
  await until('the comment taken off', () => items.lineAt(1).text === before);
  say(`comment taken off: ${items.lineAt(1).text}`);

  // What is typed on an empty line: a bracket and a quote bring their other halves.
  vscode.window.activeTextEditor.selection = new vscode.Selection(3, 0, 3, 0);
  await vscode.commands.executeCommand('type', { text: '(' });
  await vscode.commands.executeCommand('type', { text: '"' });
  await until('what is typed', () => items.lineAt(3).text !== '');
  say(`typed: ${items.lineAt(3).text}`);
  await vscode.commands.executeCommand('workbench.action.files.revert');
}

/** Where each unit of a text begins in its bytes, and after the last one. */
function offsets(text) {
  const at = new Uint32Array(text.length + 1);
  let bytes = 0;
  for (let index = 0; index < text.length; index += 1) {
    at[index] = bytes;
    const unit = text.charCodeAt(index);
    if (unit < 0x80) {
      bytes += 1;
    } else if (unit < 0x800) {
      bytes += 2;
    } else if (unit >= 0xd800 && unit < 0xdc00) {
      // The two units of a character outside the first plane are four bytes.
      index += 1;
      at[index] = bytes;
      bytes += 4;
    } else {
      bytes += 3;
    }
  }
  at[text.length] = bytes;
  return at;
}

/** What the editor takes the bytes of each text of a list for, by the grammar of
 * TextMate. The editor says the pieces of each line with the names of the rules
 * around each, one after another; the pieces of a line are as long as the line, and
 * an empty line has none. */
async function said(list, into) {
  const out = [];
  for (const file of fs.readFileSync(list, 'utf8').split('\n').filter(Boolean)) {
    const text = fs.readFileSync(file, 'utf8');
    const at = offsets(text);
    const pieces = await vscode.commands.executeCommand('_workbench.captureSyntaxTokens', vscode.Uri.file(file));
    out.push(file);
    // The lines, as the editor has them: a line ends at a line feed, at a carriage
    // return, and at the two together.
    const lines = [];
    const ends = /\r\n|\r|\n/g;
    let from = 0;
    for (let end = ends.exec(text); end !== null; end = ends.exec(text)) {
      lines.push([from, end.index]);
      from = end.index + end[0].length;
    }
    lines.push([from, text.length]);
    let next = 0;
    for (const [start, end] of lines) {
      // The names that are open in the line, each with where it began.
      const open = new Map();
      let taken = start;
      while (taken < end) {
        const piece = pieces[next];
        next += 1;
        if (piece === undefined) { throw new Error(`${file}: the pieces end before the text`); }
        const names = new Set(piece.t.split(' '));
        for (const [name, began] of open) {
          if (!names.has(name)) {
            out.push(`  ${at[began]} ${at[taken]} ${name}`);
            open.delete(name);
          }
        }
        for (const name of names) {
          if (!open.has(name)) { open.set(name, taken); }
        }
        taken += piece.c.length;
      }
      if (taken !== end) { throw new Error(`${file}: the pieces of a line are longer than the line`); }
      for (const [name, began] of open) { out.push(`  ${at[began]} ${at[end]} ${name}`); }
    }
    if (next !== pieces.length) { throw new Error(`${file}: the text ends before the pieces`); }
  }
  fs.writeFileSync(into, out.join('\n') + '\n');
}

exports.run = async function run() {
  const lines = [];
  const say = (line) => {
    lines.push(line);
    fs.writeFileSync(process.env.COTL_CHECK_OUT, lines.join('\n') + '\n');
  };
  try {
    await kept(vscode.workspace.workspaceFolders[0].uri.fsPath, say);
    if (process.env.COTL_CHECK_LIST) {
      await said(process.env.COTL_CHECK_LIST, process.env.COTL_CHECK_SAID);
      say('the grammar of TextMate: said');
    }
  } catch (error) {
    say(`stopped: ${error.stack}`);
    throw error;
  }
};
