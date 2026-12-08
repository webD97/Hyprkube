import { KubeContextSource } from "../../hooks/useContextDiscovery";
import { FormWidget } from "./formWidgets";

export type KubeconfigProvider = {
    name: string,
    form: FormWidget[],
};

export type KubeconfigProviderInstance = {
    id: string,
    provider: string,
    /** Name of the cluster list to show this instance in */
    section: string,
    /** Display name of the cluster; null if the provider failed */
    title: string | null,
    /** How to connect to the cluster; null if the provider failed */
    contextSource: KubeContextSource | null,
    /** Why the provider failed, if it did */
    error: string | null,
};
