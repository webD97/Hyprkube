import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Alert, Form, Modal } from "antd";
import addKubeconfigProviderInstance from "../../api/addKubeconfigProviderInstance";
import ScriptForm from "../../components/ScriptForm";
import { FormValues } from "../../model/scripting/formWidgets";
import { KubeconfigProvider } from "../../model/scripting/kubeconfigProviders";
import listKubeconfigProviderInstancesQuery from "../../queries/listKubeconfigProviderInstances";

export interface AddProviderInstanceModalProps {
    /** The provider to add a cluster from; the modal is closed while null */
    provider: KubeconfigProvider | null,
    onClose: () => void,
}

export default function AddProviderInstanceModal({ provider, onClose }: AddProviderInstanceModalProps) {
    const [form] = Form.useForm<FormValues>();
    const queryClient = useQueryClient();

    const addInstance = useMutation({
        mutationFn: ({ provider, values }: { provider: string, values: FormValues }) =>
            addKubeconfigProviderInstance(provider, values),
        onSuccess: async () => {
            await queryClient.invalidateQueries(listKubeconfigProviderInstancesQuery());
            close();
        },
    });

    function close() {
        addInstance.reset();
        onClose();
    }

    return (
        <Modal
            open={provider !== null}
            title={provider ? `Add cluster: ${provider.name}` : undefined}
            okText="Add"
            onOk={() => form.submit()}
            onCancel={close}
            confirmLoading={addInstance.isPending}
            destroyOnHidden
            width={720}
        >
            {
                provider && (
                    <ScriptForm
                        widgets={provider.form}
                        form={form}
                        disabled={addInstance.isPending}
                        onSubmit={values => addInstance.mutate({ provider: provider.name, values })}
                    />
                )
            }
            {
                addInstance.isError && (
                    <Alert type="error" showIcon title="The provider could not create a kubeconfig" description={String(addInstance.error)} />
                )
            }
        </Modal>
    );
}
