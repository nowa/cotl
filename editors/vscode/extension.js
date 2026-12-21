// What VS Code starts of the extension, when a file of cotl is first open: the
// client of `cotl lsp`.
'use strict';

const vscode = require('vscode');
const { start } = require('./client');

let client;

function activate(context) {
  client = start(vscode, context);
}

// The editor waits for the server to be gone.
function deactivate() {
  const old = client;
  client = undefined;
  return old ? old.stop() : undefined;
}

module.exports = { activate, deactivate };
