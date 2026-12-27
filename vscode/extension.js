const path = require('node:path');
const vscode = require('vscode');
const { LanguageClient, TransportKind } = require('vscode-languageclient/node');

let client;
let configWatcher;
let helperWatcher;

function executablePath() {
  const command = vscode.workspace.getConfiguration('chartfmt').get('executablePath', 'chartfmt');
  if (command !== 'chartfmt' && !path.isAbsolute(command)) {
    throw new Error('Set chartfmt.executablePath to an absolute path or use chartfmt from PATH.');
  }
  return command;
}

async function showStartupError() {
  const choice = await vscode.window.showErrorMessage(
    'Could not start chartfmt. Install chartfmt 1.1+ or set chartfmt.executablePath.',
    'Open Settings',
  );
  if (choice === 'Open Settings') {
    await vscode.commands.executeCommand('workbench.action.openSettings', 'chartfmt.executablePath');
  }
}

async function stopClient() {
  const current = client;
  client = undefined;
  if (!current) return;
  try {
    await current.stop();
  } catch {
    // A client that never finished starting may reject stop().
  }
}

async function startClient() {
  try {
    const command = executablePath();
    const server = { command, args: ['--lsp'], transport: TransportKind.stdio };
    const documentSelector = [
      { scheme: 'file', pattern: '**/templates/**/*.{yaml,yml,tpl,gotmpl}' },
      { scheme: 'file', pattern: '**/values.{yaml,yml}' },
      { scheme: 'file', language: 'helm' },
      { scheme: 'file', language: 'helm-template' },
    ];
    const next = new LanguageClient('chartfmt', 'chartfmt', server, {
      documentSelector,
      synchronize: { fileEvents: [configWatcher, helperWatcher] },
    });
    client = next;
    await next.start();
  } catch (error) {
    await stopClient();
    await showStartupError();
    throw error;
  }
}

async function activate(context) {
  if (!vscode.workspace.isTrusted) return;
  configWatcher = vscode.workspace.createFileSystemWatcher('**/.chartfmt.toml');
  helperWatcher = vscode.workspace.createFileSystemWatcher('**/templates/**/*.tpl');
  context.subscriptions.push(configWatcher, helperWatcher);
  context.subscriptions.push(
    vscode.workspace.onDidChangeConfiguration(async (event) => {
      if (!event.affectsConfiguration('chartfmt.executablePath')) return;
      await stopClient();
      try {
        await startClient();
      } catch {
        // The startup toast already explains the failure.
      }
    }),
  );
  await startClient();
}

async function deactivate() {
  await stopClient();
}

module.exports = { activate, deactivate };
