import { KubeContextSource } from "../../hooks/useContextDiscovery";
import { FormWidget } from "./formWidgets";

export type KubeconfigProvider = {
    name: string,
    form: FormWidget[],
};

export type KubeconfigProviderCluster = {
    /** Display name; null if it should be derived from the context name */
    title: string | null,
    /** How to connect to the cluster; null if it could not be read */
    contextSource: KubeContextSource | null,
    /** Why the cluster could not be read, if it couldn't */
    error: string | null,
};

export type KubeconfigProviderInstance = {
    id: string,
    provider: string,
    /** Name of the cluster list to show this instance in */
    section: string,
    /**
     * Whether this instance is the only one in its section (file and directory providers).
     * Actions on the instance then belong to the section instead of a single cluster.
     */
    ownsSection: boolean,
    /** Built-ins can be switched off but not removed */
    builtin: boolean,
    clusters: KubeconfigProviderCluster[],
    /** Why the provider failed, if it did */
    error: string | null,
};

export type BuiltinKubeconfigSource = {
    id: string,
    label: string,
    path: string,
    enabled: boolean,
    /** Missing built-ins are not listed as clusters */
    exists: boolean,
};
