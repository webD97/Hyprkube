import { invoke } from "@tauri-apps/api/core";
import { FormValues } from "../../model/scripting/formWidgets";
import { KubeconfigProviderInstance } from "../../model/scripting/kubeconfigProviders";

export default function addKubeconfigProviderInstance(provider: string, values: FormValues) {
    return invoke<KubeconfigProviderInstance>('add_kubeconfig_provider_instance', { provider, values });
}
