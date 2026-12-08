// Lets the user paste a complete kubeconfig. The cluster is shown under the kubeconfig's
// current-context unless a display name is given.
register_kubeconfig_provider(KubeconfigProvider(#{
    name: "Paste kubeconfig",
    section: "Static Kubeconfigs",
    form: [
        TextInput(#{
            key: "name",
            label: "Display name",
            placeholder: "Defaults to the kubeconfig's current-context",
            required: false
        }),
        TextArea(#{
            key: "kubeconfig",
            label: "Kubeconfig",
            placeholder: "apiVersion: v1\nkind: Config\n...",
            rows: 16
        }),
    ],
    title: |values| if values.name == "" { () } else { values.name },
    build: |values| values.kubeconfig
}));
