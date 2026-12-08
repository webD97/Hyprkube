import { invoke } from "@tauri-apps/api/core";

export default function removeKubeconfigProviderInstance(id: string) {
    return invoke<void>('remove_kubeconfig_provider_instance', { id });
}
