import { invoke } from "@tauri-apps/api/core";
import { BuiltinKubeconfigSource } from "../../model/scripting/kubeconfigProviders";

export default function listBuiltinKubeconfigSources() {
    return invoke<BuiltinKubeconfigSource[]>('list_builtin_kubeconfig_sources');
}
