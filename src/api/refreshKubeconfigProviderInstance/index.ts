import { invoke } from "@tauri-apps/api/core";
import { KubeconfigProviderInstance } from "../../model/scripting/kubeconfigProviders";

export default function refreshKubeconfigProviderInstance(id: string) {
    return invoke<KubeconfigProviderInstance>('refresh_kubeconfig_provider_instance', { id });
}
