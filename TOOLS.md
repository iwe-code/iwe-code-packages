# Language support

Install the language pack and its required tools. QIWE Code discovers local programs or uses a
selected executable. Install project dependencies according to the project's own instructions. The
language packs distribute editor settings and native adapters. Each external server keeps its
original distribution and license.

The first language packs and Counter require editor version 1.6.8 or later to verify their
signatures. The Tide theme supports editor version 1.6.7 or later. The stylesheet, linter, React
Native and CSS-in-JS packages require QIWE Code 1.6.11 or later.

| Pack         | Local tool and project configuration                                                                  | Supported scenarios                                                                       |
| ------------ | ----------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------- |
| CSS          | VS Code CSS Language Server from vscode-langservers-extracted 4.10.0                                  | Property values and variable definitions in the active stylesheet                         |
| ESLint       | ESLint 9.39.1 and the ESLint language server from vscode-langservers-extracted 4.10.0                 | File diagnostics and automatic fixes using the nearest flat configuration                 |
| SCSS         | Some Sass Language Server 2.3.9                                                                       | Sass module imports, forwarded variables, mixins, functions and CSS completion            |
| Less         | VS Code CSS Language Server 4.10.0 and the included QIWE Code adapter                                 | CSS completion and navigation to imported Less variables and parameterized mixins         |
| Astro        | Astro Language Server 2.17.3, Astro 5.18.2 and project TypeScript 5.8.3                               | Navigation between frontmatter and templates, component definitions, CSS value completion |
| Tailwind CSS | Tailwind CSS Language Server 0.16.0 and project Tailwind CSS 3.4.17 or 4.3.5                          | Project-specific utilities in markup, variants and class documentation                    |
| TypeScript   | TypeScript Language Server 6.1.0 and project TypeScript 5.8.3                                         | Imports, aliases, completion, definitions, diagnostics and references                     |
| React        | TypeScript pack with React 19.1.0 and matching React types                                            | JSX and TSX component definitions and property completion                                 |
| Vue          | Vue Language Server 2.2.12, Vue 3.5.13 and project TypeScript 5.8.3                                   | Component definitions and property completion in single-file components                   |
| Nuxt         | Nuxt pack, Vue pack and Nuxt 3.17.5                                                                   | Auto-imported components, composables and literal NuxtLink pages                          |
| SvelteKit    | SvelteKit pack, Svelte pack and SvelteKit 2.20.8                                                      | Pages from links, $lib components and typed load data                                     |
| Svelte       | Svelte Language Server 0.17.27, Svelte 5.28.2 and project TypeScript 5.8.3                            | Component definitions and property completion inside Svelte files                         |
| Angular      | Angular Language Server 19.2.4, project Angular Language Service 19.2.15 and project TypeScript 5.8.3 | External and inline template definitions and property completion                          |
| Python       | Pyright 1.1.414 and the selected project interpreter                                                  | Local modules, the project environment, completion and definitions                        |
| Go           | gopls 0.24.0 and a compatible Go toolchain on PATH                                                    | Module navigation, workspaces, completion and named template definitions                  |
| PHP          | Intelephense 1.18.5 and a Composer project                                                            | Local classes, dependencies, completion and definitions                                   |
| Next.js      | React pack and the included QIWE Code adapter                                                         | App Router and Pages Router paths, including dynamic segments                             |
| Django       | Python pack and the included QIWE Code adapter                                                        | Literal template paths and named routes                                                   |
| Laravel      | PHP pack and the included QIWE Code adapter                                                           | Literal Blade view names and named routes                                                 |

Vue 2.2.12 uses its TypeScript service in non-hybrid mode. Install this server version for the Vue
pack. Vue server 3 uses a different integration protocol. Angular needs the project's Angular
Language Service for its compiler version. Use the Node.js version supported by the selected tools.
Go template associations include `.tmpl`, `.gotmpl` and `.gohtml`.

Vue resolves typed props and scoped slots in `<script setup>` components. QIWE follows a static Vue
event binding to a matching `defineEmits` declaration when the Vue server resolves the binding to
itself. Svelte resolves `$bindable` bindings on components using `$props`. Both servers provide CSS
documentation in component styles. Angular resolves signal inputs, outputs, directives, pipes and
external stylesheets. QIWE projects literal Angular component styles into CSS for hover and
completion. Dynamic expressions remain in TypeScript.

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

- Next.js recognizes default `next/link` imports and aliases. Open
  `tests/projects/next/app/page.tsx` to try the links. The adapter follows literal `href` strings
  and static templates into App Router or Pages Router pages. It also accepts an object with a
  literal first `pathname` property. Each router prefers its root directory over `src/`. Static
  segments take priority over dynamic segments. Single parameters take priority over catch-all
  parameters. Both required and optional catch-all segments work. Matching route groups omit their
  parentheses from the URL. Equally specific source files appear together. Layouts, API routes,
  private app directories, slots, and intercepting routes are excluded. The adapter uses the default
  page extensions. Rewrites, custom routing configuration, and runtime expressions require
  project-specific information.
- Nuxt resolves literal `to` attributes on `NuxtLink` against conventional `pages/` or `app/pages/`
  directories. Static paths take precedence over parameter paths. The adapter reads a literal
  `srcDir` setting. Before project preparation, it finds components and top-level composables in the
  standard source directories. After preparation, it also reads relative local sources from
  `.nuxt/components.d.ts` and `.nuxt/imports.d.ts`. Open `tests/projects/nuxt/app.vue` and follow
  `useGreeting`, `ProfileCard`, and `/people/ada`.
- SvelteKit resolves literal links to `+page.svelte` under `src/routes`, including route groups and
  optional parameters. The adapter reads a literal `kit.files.routes` setting. Runtime matchers and
  interpolated links require project-specific information. Open
  `tests/projects/sveltekit/src/routes/+page.svelte`. Run the project's normal `svelte-kit sync` to
  generate types. The Svelte pack follows the `$lib` component and `data.title` to the page load
  function.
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

## Tailwind project fixtures

Open either `tests/projects/tailwind-v3` or `tests/projects/tailwind-v4`. The v3 configuration
defines the Orchid color. The v4 stylesheet defines the Fern color. Complete `bg-` inside a class or
an `@apply` directive. Each project supplies its own token. Hover over `w-[19px]` to inspect its
CSS. Hover over the responsive hover variant with the `/50` opacity modifier. In a v4 stylesheet,
start a line with `@`. The CSS and Tailwind packages contribute `@media` and `@theme`. The list
shows `@layer` once. Disabling Tailwind leaves CSS suggestions available.

## Next.js navigation fixture

The Next.js fixture uses Next.js 15.3.1, React 19.1.0, and TypeScript 5.8.3. Open
`tests/projects/next/app/page.tsx`. Follow the links to a static page, a dynamic product, an archive
entry, and help topics. The archive's `new` page takes priority over `[entry]`. The catalog link
opens its page inside a route group. Open `components/Resources.tsx` in that project. The TypeScript
provider resolves the catalog type through the project's alias. It opens the declarations for
`next/link`, `next/image`, and `next/script`. Following the JSX `Script` component opens its
implementation declaration inside Next.js. The Next.js navigation adapter yields these symbols to
the TypeScript provider.

## Styles in React projects

Install the TypeScript language server 6.1.0 and TypeScript 5.8.3 for these examples. The React
Native and Unistyles packages use the project's installed types. The Emotion and styled-components
packages also use the CSS server. Use vscode-langservers-extracted 4.10.0 for CSS completion and
documentation inside tagged templates.

| Package                | Fixture                                                                   | Operation                                                                                                   |
| ---------------------- | ------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------- |
| React Native           | `react-native/App.tsx`, React Native 0.81.5                               | Open a named style used in JSX. Complete properties of ViewStyle, TextStyle and ImageStyle.                 |
| React Native with Expo | `expo/App.tsx`, Expo 54.0.30                                              | Open the heading style from the registered root component.                                                  |
| React Native Unistyles | `react-native-unistyles/App.tsx`, Unistyles 3.0.16                        | Choose a size variant. Open the style and its theme token. Complete breakpoints and runtime insets.         |
| React Native Unistyles | `unistyles-v2/App.tsx`, Unistyles 2.31.0                                  | Follow a v2 `useStyles` style into its `createStyleSheet` declaration.                                      |
| styled-components      | `styled-components/App.tsx` and `Mobile.tsx`, version 6.1.19              | Inspect CSS in web and native templates. Open typed theme tokens inside interpolations.                     |
| Emotion                | `emotion/App.tsx`, React 11.14.0 and styled 11.14.1 packages from Emotion | Inspect CSS in both tagged templates. Follow theme tokens from a callback, an interpolation, or a CSS prop. |

The Unistyles v3 example configures the Babel plugin and uses Nitro Modules 0.29.3. The v2 example
has separate dependencies. After preparing fixtures, install its dependencies from its own package
manifest. Use `npm install --ignore-scripts --no-package-lock --legacy-peer-deps` inside that
temporary fixture directory. These editor checks require project types. They do not run a mobile
simulator.

## Real server checks

Fixtures under `tests/projects` describe small independent workspaces. Install the listed tool
versions in a test environment. Run `python3 tools/prepare_fixtures.py TEMP/projects --node-modules
ABSOLUTE_NODE_MODULES`. The tool prepares an isolated environment and generates the Composer
autoloader. Run `nuxt prepare` inside the isolated Nuxt fixture. Run `svelte-kit sync` inside the
isolated SvelteKit fixture. Use `python3 tools/probe.py --native-only TEMP/projects nuxt sveltekit`
before preparation to check source navigation.

Build the native adapter with `make build`. Place the language servers and a compatible Go toolchain
on PATH. Run `python3 tools/probe.py TEMP/projects`. The probe checks each actual location or
suggestion against `tests/scenarios.json`. Additional scenarios in `tests/analysis.json` check
symbol references and diagnostics after unsaved edits. QIWE Code runtime checks use these same
projects to verify routing through the editor.

### Sass, Stylus, PostCSS and CSS Modules

Sass uses `some-sass-language-server@2.3.9` for the indented syntax, SassDoc, module variables and
mixins. Stylus uses `stylus-language-server@0.12.0` for imported variables, mixins, diagnostics and
formatting. Both accept `--stdio`.

To find references to an imported variable, start from its use in the importing file. In the
fixtures, both servers include the use inside the imported mixin. Starting from the declaration,
Some Sass 2.3.9 returned no locations. Stylus 0.12.0 returned the local use only.

Open `Check.sass` or `Check.styl` and leave a parenthesis unmatched in its final declaration. Both
language servers report the syntax error. Restoring the declaration clears it. To format the Sass
project, install dprint 0.64.3. Its project configuration selects the Malva 0.16.1 plugin for
indented Sass. The Stylus project uses the language server's formatter. Use the editor's Format
command after changing the two nested indentation levels. Both examples use two spaces.
[Malva documentation](https://github.com/g-plane/malva)

PostCSS uses `vscode-langservers-extracted@4.10.0`. The profile recognizes PostCSS configuration
files. It associates `.pcss` and `.postcss` with the CSS server. QIWE supplies completion and
validation data for `@define-mixin` and `@mixin` when the project declares `postcss-mixins`. Other
unknown directives keep their diagnostics.

CSS Modules uses `typescript-language-server@6.1.0` and the project's
`@css-modules-kit/ts-plugin@1.4.2`. Install the plugin and TypeScript in the project. Set
`cmkOptions.enabled` to `true` in `tsconfig.json`. The fixture uses TypeScript 5.8.3. The plugin
resolves dot and bracket access, module-local CSS classes and `composes` across files.

### Stylelint

Install the Stylelint pack and `@stylelint/language-server` 1.2.0. Install Stylelint in the project.
The test project uses Stylelint 16.26.1. Its root requires short hexadecimal colors. Its nested
folder requires long hexadecimal colors. The tests change unsaved source and restore it in each
folder. Configure custom syntax in Stylelint when checking a preprocessor.

## Stylesheet module navigation

In SCSS, Go to Definition opens local partials from `@use` and `@forward`. It follows namespaced
references to forwarded variables, mixins and functions through Some Sass. The editor opens Sass
document links when the provider returns a link for the import path. The VS Code CSS server handles
same-file SCSS references when Some Sass has no locations. Some Sass 2.3.9 returned no reference
locations from a forwarded variable declaration to this fixture's consumer.

In Less, Go to Definition opens quoted relative imports with explicit or implicit `.less`
extensions. The adapter follows nested imports to exported variables and parameterized mixins. It
reads open buffers and limits searches to the current workspace. Imports with interpolated paths
need a concrete compile-time value. The adapter follows static paths.

The CSS package includes the native `styles` adapter for static class navigation. It reads literal
HTML and JSX class attributes, Vue class bindings, and Svelte class directives. Local component
styles take priority. External stylesheet links and imports constrain matches. The adapter
recognizes animation names and keyframe declarations in CSS. It excludes CSS Modules and nested
packages from a global stylesheet search. The `style-navigation` project covers both directions.

The three `StyleContexts` fixtures cover HTML, Vue and Svelte. Complete CSS values inside style
elements and literal style attributes. Inspect the documentation for `display` in each component. In
Vue, follow the template's `$style` property to its module class. Follow the scoped SCSS variable to
its declaration. In Svelte, install the SCSS package and follow the SCSS variable inside `<style
lang="scss">`. The editor maps the result to the component's declaration line.

## Two installed Next.js versions

Copy `tests/projects/pnpm-versions` into a temporary directory. Run `pnpm install --ignore-scripts`
inside the copied workspace. Open `apps/first/App.tsx` and follow `next/script`. Repeat from
`apps/second/App.tsx`. Their package manifests select Next.js 14.2.31 and 15.3.1 respectively. The
pnpm 9.15.1 workspace links each application to its own installed package in `node_modules/.pnpm`.
Run the editor's ignored `pnpm_workspace_opens_the_dependency_installed_for_each_importer` test to
check both targets and the return locations. Set `IWE_LANGUAGE_PACK_FIXTURES` to the parent of the
copied workspace. Set `IWE_LANGUAGE_PACK_SOURCES` to this repository and add the workspace's
`node_modules/.bin` directory to `PATH`.

## ESLint and Vite project checks

Install the ESLint package, the external `vscode-eslint-language-server` executable and the
project's ESLint dependency. The profile selects the file's working directory. ESLint discovers the
nearest `eslint.config.mjs` in the fixture. The root project requires semicolons. The nested project
removes semicolons. The `no-debugger` rule has no automatic fix. The optional editor test exercises
**Apply automatic fixes to this file** and Undo on unsaved documents.

The `vite-aliases` fixture defines a shared alias, a conflicting alias and a build-only alias.
Install its pinned dependencies and run `node node_modules/vite/bin/vite.js build` from the fixture
directory. TypeScript follows `paths` in its project. A nested `jsconfig.json` selects a different
source file. Vite uses `resolve.alias` at build time. Its compiled output exports `TYPE_ALIAS`,
`VITE_ALIAS` and `VITE_ALIAS` in that order. QIWE's TypeScript provider reports the build-only
import as unresolved. [TypeScript path mappings](https://www.typescriptlang.org/tsconfig/paths.html)
and [Vite aliases](https://vite.dev/config/shared-options.html#resolve-alias).
