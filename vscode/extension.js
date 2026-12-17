const path = require('node:path');
const vscode = require('vscode');
const { LanguageClient, TransportKind } = require('vscode-languageclient/node');

let client;
async function activate() {
  if (!vscode.workspace.isTrusted) return;
  const command = vscode.workspace.getConfiguration('chartfmt').get('executablePath', 'chartfmt');
  if (command !== 'chartfmt' && !path.isAbsolute(command)) {
    throw new Error('Set chartfmt.executablePath to an absolute path or use chartfmt from PATH.');
  }
  const server = { command, args: ['--lsp'], transport: TransportKind.stdio };
  const documentSelector = [
    { scheme: 'file', pattern: '**/templates/**/*.{yaml,yml,tpl,gotmpl}' },
    { scheme: 'file', language: 'helm' },
    { scheme: 'file', language: 'helm-template' },
  ];
  client = new LanguageClient('chartfmt', 'chartfmt', server, { documentSelector });
  try {
    await client.start();
  } catch (error) {
    vscode.window.showErrorMessage('Could not start chartfmt. Install chartfmt 1.1+ or set chartfmt.executablePath and reload VS Code.');
    throw error;
  }
}

async function deactivate() {
  if (client) await client.stop();
}

module.exports = { activate, deactivate };
