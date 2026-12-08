import { invoke } from "@tauri-apps/api/core";

export default function setBuiltinKubeconfigSourceEnabled(id: string, enabled: boolean) {
    return invoke<void>('set_builtin_kubeconfig_source_enabled', { id, enabled });
}
