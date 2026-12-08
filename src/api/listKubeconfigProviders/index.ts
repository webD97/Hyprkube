import { invoke } from "@tauri-apps/api/core";
import { KubeconfigProvider } from "../../model/scripting/kubeconfigProviders";

export default function listKubeconfigProviders() {
    return invoke<KubeconfigProvider[]>('list_kubeconfig_providers');
}
