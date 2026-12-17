const vscode = require('vscode');
const assert = require('node:assert/strict');

exports.run = async function () {
  const file = vscode.Uri.joinPath(vscode.workspace.workspaceFolders[0].uri, 'templates', 'example.yaml');
  const doc = await vscode.workspace.openTextDocument(file);
  const editor = await vscode.window.showTextDocument(doc);
  await vscode.extensions.getExtension('ReachR8.chartfmt').activate();
  async function waitDiagnostic(severity) {
    for (let i = 0; i < 100; i++) {
      if (vscode.languages.getDiagnostics(file).some(d => d.source === 'chartfmt' && d.severity === severity)) return;
      await new Promise(resolve => setTimeout(resolve, 100));
    }
    assert.fail('missing chartfmt diagnostic');
  }
  await waitDiagnostic(vscode.DiagnosticSeverity.Information);
  const edits = () => vscode.commands.executeCommand('vscode.executeFormatDocumentProvider', file, { tabSize: 2, insertSpaces: true });
  // VS Code may minimize a whole-document edit to a whitespace deletion.
  const edit = new vscode.WorkspaceEdit();
  edit.set(file, await edits());
  assert.equal(await vscode.workspace.applyEdit(edit), true);
  assert.equal(doc.getText(), 'kind: ConfigMap\n');
  assert.equal((await edits() || []).length, 0);
  await editor.edit(e => e.insert(new vscode.Position(1, 0), '{{ if .Values.missing }}\n'));
  await waitDiagnostic(vscode.DiagnosticSeverity.Warning);
  assert.equal((await edits() || []).length, 0);
  await vscode.commands.executeCommand('workbench.action.revertAndCloseActiveEditor');
};
