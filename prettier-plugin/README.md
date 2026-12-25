# Editor integrations and Prettier 3

Install [chartfmt](https://github.com/ReachR8/chartfmt/releases/tag/v1.1.2) and make sure the editor can find
`chartfmt` on PATH. These integrations format the current buffer through stdin.
Try manual formatting first. Saving the result can apply partial previews even
with `partial_writes = false`. Use `chartfmt --check ./my-chart` in CI to catch
skips and partial results that Prettier can consider clean.

The plugin passes the buffer path as `--stdin-filepath` so config discovery,
`exclude` patterns and values or helper detection follow that file. To check
YAML templates with local helper definitions available for analysis, run
`chartfmt --yaml-only --check ./my-chart` with chartfmt 1.0.0 or newer. This
leaves helper files untouched.

## Prettier

Use Node 20+ and install the plugin in your chart project.

```sh
npm install --save-dev prettier@3 prettier-plugin-chartfmt
```

Merge this override into your project's `.prettierrc.json`. Narrow the glob if
you also have unrelated templates directories.

```json
{
  "plugins": ["prettier-plugin-chartfmt"],
  "overrides": [
    {
      "files": "**/templates/**/*.{yaml,yml,tpl,gotmpl}",
      "options": { "parser": "chartfmt", "endOfLine": "auto" }
    }
  ]
}
```

Preview one file with `npx prettier my-chart/templates/deployment.yaml`.
Use `.prettierignore` to exclude generated templates in the editor. The plugin
also forwards the buffer path so CLI `exclude` patterns apply. Use whole-file
formatting. Prettier normalizes mixed line endings and may handle empty inputs
itself. The plugin runs one chartfmt process per document from the file's
directory so nested .chartfmt.toml settings work. The plugin does not register
any extensions globally.

## VS Code

Follow the Prettier setup above. Install [Prettier for VS Code](https://github.com/prettier/prettier-vscode)
and open a trusted workspace using its local Prettier installation. Merge
this into `.vscode/settings.json` so Helm language modes can select Prettier.

```json
{
  "prettier.documentSelectors": ["**/templates/**/*.{yaml,yml,tpl,gotmpl}"]
}
```

Open a template and choose **Format Document With… → Prettier**.

## Zed

With the Helm extension enabled, use the language name shown by Zed in
[language settings](https://zed.dev/docs/configuring-languages). For Helm mode use

```json
{
  "languages": {
    "Helm": {
      "formatter": { "external": { "command": "chartfmt", "arguments": ["-"] } },
      "format_on_save": "off"
    }
  }
}
```

Run Format Document. Direct stdin integrations discover configuration from
the formatter's working directory. Open the chart root as your project.

## Vim and Neovim

With a POSIX shell (including Git Bash), add this to vimrc or init.vim. Run `:Chartfmt` inside a saved template buffer.
It formats unsaved edits using the current working directory. This filter suppresses diagnostics to keep them out of the buffer. Run chartfmt directly for skip reasons.

```vim
function! ChartfmtBuffer() abort
  let source = join(getline(1, '$'), "\n") . (&endofline ? "\n" : "")
  let result = systemlist('chartfmt - 2>/dev/null', source)
  if v:shell_error || empty(result)
    echoerr 'chartfmt failed'
    return
  endif
  call setline(1, result)
  if line('$') > len(result)
    call deletebufline('%', len(result) + 1, '$')
  endif
endfunction
command! Chartfmt call ChartfmtBuffer()
```
