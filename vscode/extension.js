const path = require('node:path');
const vscode = require('vscode');
const { LanguageClient, TransportKind } = require('vscode-languageclient/node');

let client;
let configWatcher;

function executablePath() {
  const command = vscode.workspace.getConfiguration('chartfmt').get('executablePath', 'chartfmt');
  if (command !== 'chartfmt' && !path.isAbsolute(command)) {
    throw new Error('Set chartfmt.executablePath to an absolute path or use chartfmt from PATH.');
  }
  return command;
}

async function startClient() {
  const command = executablePath();
  const server = { command, args: ['--lsp'], transport: TransportKind.stdio };
  const documentSelector = [
    { scheme: 'file', pattern: '**/templates/**/*.{yaml,yml,tpl,gotmpl}' },
    { scheme: 'file', pattern: '**/values.{yaml,yml}' },
    { scheme: 'file', language: 'helm' },
    { scheme: 'file', language: 'helm-template' },
  ];
  client = new LanguageClient('chartfmt', 'chartfmt', server, {
    documentSelector,
    synchronize: { fileEvents: configWatcher },
  });
  try {
    await client.start();
  } catch (error) {
    const choice = await vscode.window.showErrorMessage(
      'Could not start chartfmt. Install chartfmt 1.1+ or set chartfmt.executablePath.',
      'Open Settings',
    );
    if (choice === 'Open Settings') {
      await vscode.commands.executeCommand('workbench.action.openSettings', 'chartfmt.executablePath');
    }
    throw error;
  }
}

async function activate(context) {
  if (!vscode.workspace.isTrusted) return;
  configWatcher = vscode.workspace.createFileSystemWatcher('**/.chartfmt.toml');
  context.subscriptions.push(configWatcher);
  context.subscriptions.push(
    vscode.workspace.onDidChangeConfiguration(async (event) => {
      if (!event.affectsConfiguration('chartfmt.executablePath')) return;
      if (client) {
        await client.stop();
        client = undefined;
      }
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
  if (client) await client.stop();
}

module.exports = { activate, deactivate };
