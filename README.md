# Hyprkube
## Introduction
Managing large fleets of Kubernetes clusters can be challenging and repetitive. Hyprkube aims to
make a cluster administrator's life easier by rethinking how we interact with resources in Kubernetes.

Please note that this project is still far away from an MVP-status and is not suitable for production use.

## Highlights
- **Customizable resource views** allow you to build resource tables that show exactly what you want to see - powered
by [Rhai](https://rhai.rs/) scripts.
- **Pinned Kinds** allow you to focus on the resources you care about - no more scrolling through
an endless list of CRDs
- **Extensions** allow you to extend the functionality of Hyprkube in a safe and controlled manner.

## Cluster sources
Hyprkube lists every context of these kubeconfigs on the cluster overview:

| Source | Location |
|---|---|
| `~/.kube/config` | the default kubeconfig |
| Lens | every file in Lens' `kubeconfigs` directory inside your config directory (e.g. `~/.config/Lens/kubeconfigs`) |
| OpenLens | the same for OpenLens |
| Freelens | the same for Freelens |

These built-in sources are always present but can be switched off via _Built-in sources…_ or the ⚙️ next to their
heading. A source whose file or directory doesn't exist is not shown.

More kubeconfigs can be added via _Add cluster from provider…_:

- _Kubeconfig directory_ lists every context of every file in a directory (hidden files and subdirectories are skipped).
- _Paste kubeconfig_ and the providers of installed extensions, see [Kubeconfig providers](#kubeconfig-providers).

Files are re-read whenever the cluster overview is opened, so new contexts show up without a restart. Only the path is
saved, never the file's content.

## Development
Hyprkube is built on [Tauri](https://tauri.app) and [React](https://react.dev).
Follow the official [Tauri docs](https://tauri.app/start/prerequisites/) to learn how to setup the
development environment, including installing Node.js and Rust.

## Building
Hyprkube can be built by running `npm run tauri build`. The build process currently produces deb and rpm packages.
Other platform might follow at some point.

## Extensions
Hyprkube can be extended to integrate with your daily workflows by creating extensions. These extensions can be used to
extend the context menus of Kubernetes resources with custom actions, to present resources in custom tables and to add
clusters through kubeconfig providers. Extensions can be placed in:

- Linux: `~/.local/share/de.webd97.hyprkube/extensions`
- macOS: `~/Library/Application Support/de.webd97.hyprkube/extensions`
- Windows: `%APPDATA%\Roaming\de.webd97.hyprkube\extensions`

Each extension is a directory with the following optional subdirectories - depending on the functionality that you want
to add. The capabilities of each script are determined by the subdirectory they live in. At runtime, these are mapped to
specialized scripting engines with exactly the features that are permitted. This ensures both fast execution and also
prevents undesirable side effects if a scripts tries to do things that it should not do.

```
~/.local/share/de.webd97.hyprkube/extensions
├── cert-manager
│   └── menus
│       ├── 000-my-shortcuts.rhai
│       └── 100-extras.rhai
└── fleet
    ├── menus
    │   └── 000-gitrepo.rhai
    └── presentations
        ├── gitrepo.rhai
        └── bundle.rhai
```

For scripting examples, patterns and best practices, refer to the bundled scripts powering the out-of-box experience in
[./src-tauri/scripts/core](./src-tauri/scripts/core/).

### Custom resource context menus
Scripts in the `menus` subdirectory can be used to extend the context menus of Kubernetes resources. The following
Rhai modules are available:

- `base64`
- `kube`
- `frontend`
- `clipboard`

### Custom resource presentations
Scripts in the `presentations` subdirectory can be used to configure specialized presentations of resources when
Hyprkube displays a resource table. The script has access to the full Kubernetes resource and can display any data
it finds useful.

No additional modules are available.

### Kubeconfig providers
Scripts in the `kubeconfig-providers` subdirectory turn user input into kubeconfigs. On the cluster overview, the user
picks a provider via _Add cluster from provider…_, fills in its form and gets a new cluster card for the kubeconfig's
`current-context`.

Hyprkube saves only the entered values, never the generated kubeconfig. Every saved provider is re-run on each start
(and when choosing _Refresh_ on its card), so changes to a provider script always take effect. A saved provider can be
removed from its card's ⚙️ menu.

```rhai
register_kubeconfig_provider(KubeconfigProvider(#{
    // Identifies the provider and labels it in the "Add cluster from provider…" menu
    name: "Acme dev clusters",
    // Optional: heading of the cluster list its clusters appear in (default: `name`)
    section: "Acme",
    form: [
        TextInput(#{ key: "region", label: "Region", placeholder: "eu-west-1" }),
        TextInput(#{ key: "cluster", label: "Cluster name" }),
    ],
    // Optional: display name of the cluster. Return () to fall back to the context name.
    title: |values| `${values.cluster} (${values.region})`,
    // Must return the kubeconfig as a YAML string with a valid current-context
    build: |values| `apiVersion: v1
kind: Config
current-context: ${values.cluster}
...`
}));
```

Provider closures are pure: besides the [form widgets](#form-widgets), only the `base64` module is available, and the
number of operations per call is limited. A provider's `name` identifies it: saved clusters refer to their provider by name,
so renaming a provider orphans them. If two scripts register the same name, the first one wins. The names of the built-in
_Kubeconfig file_ and _Kubeconfig directory_ providers are reserved.

Hyprkube ships the _Paste kubeconfig_ provider, which accepts a complete kubeconfig and lists it under _Static Kubeconfigs_. Paths inside the kubeconfig (e.g.
`certificate-authority: ./ca.crt`) cannot be resolved because there is no file they could be relative to, so use the
inline `*-data` fields instead.

> [!WARNING]
> Entered values are stored unencrypted in `persistence/credentials` inside the app data directory (readable only by
> your user on Linux and macOS). If a provider asks for credentials or you paste a kubeconfig containing credentials,
> they end up in this file, just like they would in `~/.kube/config`.

### Form widgets
Scripting features that need input from the user accept a list of form widgets, which Hyprkube renders as a form. The
entered values are passed to the script as a map keyed by each widget's `key`. Optional values that were left empty
are passed as the widget's `default`, or as an empty string.

All widgets accept these properties:

| Property      | Required | Description                                             |
|---------------|----------|---------------------------------------------------------|
| `key`         | yes      | Key of the value in the map passed to the script        |
| `label`       | yes      | Label shown next to the widget                          |
| `placeholder` | no       | Hint shown in the empty widget                          |
| `default`     | no       | Pre-filled value                                        |
| `required`    | no       | Whether a non-blank value is required (default: `true`) |

Available widgets:

- `TextInput(#{...})`: a single-line text input
- `TextArea(#{...})`: a multi-line text input; accepts `rows` (default: `8`) to set its height
