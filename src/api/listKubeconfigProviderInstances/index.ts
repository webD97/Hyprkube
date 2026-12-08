import { invoke } from "@tauri-apps/api/core";
import { KubeconfigProviderInstance } from "../../model/scripting/kubeconfigProviders";

export default function listKubeconfigProviderInstances() {
    return invoke<KubeconfigProviderInstance[]>('list_kubeconfig_provider_instances');
}
