import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Alert, Modal, Switch, Tag } from "antd";
import setBuiltinKubeconfigSourceEnabled from "../../api/setBuiltinKubeconfigSourceEnabled";
import listBuiltinKubeconfigSourcesQuery from "../../queries/listBuiltinKubeconfigSources";
import listKubeconfigProviderInstancesQuery from "../../queries/listKubeconfigProviderInstances";
import classes from './styles.module.css';

export interface BuiltinSourcesModalProps {
    open: boolean,
    onClose: () => void,
}

export default function BuiltinSourcesModal({ open, onClose }: BuiltinSourcesModalProps) {
    const queryClient = useQueryClient();

    const sources = useQuery({
        ...listBuiltinKubeconfigSourcesQuery(),
        enabled: open,
    });

    const setEnabled = useMutation({
        mutationFn: ({ id, enabled }: { id: string, enabled: boolean }) =>
            setBuiltinKubeconfigSourceEnabled(id, enabled),
        onSettled: () => Promise.all([
            queryClient.invalidateQueries(listBuiltinKubeconfigSourcesQuery()),
            queryClient.invalidateQueries(listKubeconfigProviderInstancesQuery()),
        ]),
    });

    return (
        <Modal
            open={open}
            title="Built-in sources"
            footer={null}
            onCancel={onClose}
            destroyOnHidden
            width={640}
        >
            <p>Hyprkube lists the clusters from these locations unless you switch them off.</p>
            <div className={classes.sources}>
                {
                    sources.data?.map(source => (
                        <div key={source.id} className={classes.source}>
                            <Switch
                                checked={source.enabled}
                                loading={setEnabled.isPending && setEnabled.variables.id === source.id}
                                onChange={enabled => setEnabled.mutate({ id: source.id, enabled })}
                            />
                            <div>
                                <div>
                                    {source.label}
                                    {!source.exists && <Tag className={classes.tag}>not found</Tag>}
                                </div>
                                <code className={classes.path}>{source.path}</code>
                            </div>
                        </div>
                    ))
                }
            </div>
            {
                sources.isError && (
                    <Alert type="error" showIcon title="The built-in sources could not be loaded" description={String(sources.error)} />
                )
            }
            {
                setEnabled.isError && (
                    <Alert type="error" showIcon title="The setting could not be saved" description={String(setEnabled.error)} />
                )
            }
        </Modal>
    );
}
