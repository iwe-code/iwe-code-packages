# Language support

Install the language pack and its required tools. IWE discovers local programs or uses a selected
executable. Install project dependencies according to the project's own instructions. The language
packs distribute IWE settings and IWE adapters. Each external server keeps its original distribution
and license.

Language packages require an editor with the language package API. The initial version floor is
1.6.8-0, which includes 1.6.8-dev.1. IWE 1.6.7 supports manual installation of themes and modules.

| Pack       | Local tool and project configuration                                                                  | Supported scenarios                                                      |
| ---------- | ----------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------ |
| TypeScript | TypeScript Language Server 6.1.0 and project TypeScript 5.8.3                                         | Imports, aliases, completion, definitions, diagnostics and references    |
| React      | TypeScript pack with React 19.1.0 and matching React types                                            | JSX and TSX component definitions and property completion                |
| Vue        | Vue Language Server 2.2.12, Vue 3.5.13 and project TypeScript 5.8.3                                   | Component definitions and property completion in single-file components  |
| Svelte     | Svelte Language Server 0.17.27, Svelte 5.28.2 and project TypeScript 5.8.3                            | Component definitions and property completion inside Svelte files        |
| Angular    | Angular Language Server 19.2.4, project Angular Language Service 19.2.15 and project TypeScript 5.8.3 | External and inline template definitions and property completion         |
| Python     | Pyright 1.1.414 and the selected project interpreter                                                  | Local modules, the project environment, completion and definitions       |
| Go         | gopls 0.24.0 and a compatible Go toolchain on PATH                                                    | Module navigation, workspaces, completion and named template definitions |
| PHP        | Intelephense 1.18.5 and a Composer project                                                            | Local classes, dependencies, completion and definitions                  |
| Next.js    | React pack and the included IWE adapter                                                               | Static App Router pages in `app` and `src/app`                           |
| Django     | Python pack and the included IWE adapter                                                              | Literal template paths and named routes                                  |
| Laravel    | PHP pack and the included IWE adapter                                                                 | Literal Blade view names and named routes                                |

Vue 2.2.12 uses its TypeScript service in non-hybrid mode. Install this server version for the Vue
pack. Vue server 3 uses a different integration protocol. Angular needs the project's Angular
Language Service for its compiler version. Use the Node.js version supported by the selected tools.
Go template associations include `.tmpl`, `.gotmpl` and `.gohtml`.

## Upstream distributions

- [TypeScript Language Server](https://github.com/typescript-language-server/typescript-language-server)
  uses Apache-2.0.
- [Vue Language Tools](https://github.com/vuejs/language-tools) uses MIT.
- [Svelte Language Tools](https://github.com/sveltejs/language-tools) uses MIT.
- [Angular's editor integration](https://github.com/angular/vscode-ng-language-service) uses MIT.
- [Pyright](https://github.com/microsoft/pyright) uses MIT.
- [gopls](https://go.dev/gopls/) uses the Go tools license.
- [Intelephense](https://intelephense.com/docs) uses its publisher's license. Install Intelephense
  through its publisher.

## Navigation adapters

The adapters resolve source literals without executing project code. They constrain all returned
paths to the active project. They read open editor snapshots for changed route declarations.

- Next.js recognizes default imports from `next/link`, including import aliases. It follows literal
  `href` paths and route groups. Dynamic segments, intercepting routes, parallel slots and computed
  destinations require additional project-specific information.
- Django resolves conventional `templates/` directories, `render()`, `get_template()`, template
  inheritance, and template includes. It reads literal route names from `urls.py`. Supported calls
  include `reverse()`, `reverse_lazy()`, and `redirect()`. Template `url` tags use the same lookup.
  One explicit `app_name` namespace is supported. Runtime URL configuration can require additional
  information.
- Laravel resolves `view()` and `View::make()` against `resources/views`. It reads literal
  `->name()` calls in files under `routes`. Literal `route()` calls also work in Blade echo
  expressions. Dynamic names, route group prefixes and custom view paths require additional
  information.

The adapters search at most 24,000 entries per request and descend up to 32 levels. They exclude
symlinks and dependency directories. The reader limits each source file to 2 MiB.

## Real server checks

Fixtures under `tests/projects` describe small independent workspaces. Install the listed tool
versions in a test environment. Run `python3 tools/prepare_fixtures.py TEMP/projects --node-modules
ABSOLUTE_NODE_MODULES`. The tool prepares an isolated environment and generates the Composer
autoloader.

Build the native adapter with `make build`. Place the language servers and a compatible Go toolchain
on PATH. Run `python3 tools/probe.py TEMP/projects`. The probe checks each actual location or
suggestion against `tests/scenarios.json`. Additional scenarios in `tests/analysis.json` check
symbol references and diagnostics after unsaved edits. IWE runtime checks use these same projects to
verify routing through the editor.
