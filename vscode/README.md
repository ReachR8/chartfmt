# chartfmt for VS Code

Format Helm templates and see diagnostics as you type. The extension uses the chartfmt language server on your machine and never executes Helm templates.

1. Install chartfmt 1.1 or newer from [GitHub Releases](https://github.com/ReachR8/chartfmt/releases) and put it on PATH.
2. Download the matching VSIX and run **Extensions: Install from VSIX** in VS Code.
3. Open a trusted chart folder and choose **Format Document With… → chartfmt** inside `templates/`.

Set `chartfmt.executablePath` to an absolute path in user settings if needed, then reload the window. The server reads the nearest `.chartfmt.toml`. Incomplete files get diagnostics and no edits. The server validates individual buffers. Use the CLI on the full chart to resolve helpers in other files.

For format on save with the Helm language mode, add this to settings.json.

```json
{
  "[helm]": {
    "editor.defaultFormatter": "ReachR8.chartfmt",
    "editor.formatOnSave": true
  }
}
```
