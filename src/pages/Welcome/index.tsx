import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { App, Button, Dropdown, MenuProps } from "antd";
import { use, useRef, useState } from "react";
import refreshKubeconfigProviderInstance from "../../api/refreshKubeconfigProviderInstance";
import removeKubeconfigProviderInstance from "../../api/removeKubeconfigProviderInstance";
import ClusterCard from "../../components/ClusterCard";
import AddProviderInstanceModal from "../../containers/AddProviderInstanceModal";
import MegaTabsContext from "../../contexts/MegaTabs";
import { KubeContextSource } from "../../hooks/useContextDiscovery";
import useIntersectionObserver from "../../hooks/useIntersectionObserver";
import { KubeconfigProvider, KubeconfigProviderInstance } from "../../model/scripting/kubeconfigProviders";
import discoverContextsQuery from "../../queries/discoverContexts";
import getApiServerGitVersionQuery from "../../queries/getApiServerGitVersion";
import listKubeconfigProviderInstancesQuery from "../../queries/listKubeconfigProviderInstances";
import listKubeconfigProvidersQuery from "../../queries/listKubeconfigProviders";
import { capitalizeFirstLetter } from "../../utils/strings";
import ClusterView from "../ClusterView";
import classes from './styles.module.css';

export default function Welcome() {
    const { replaceActiveTab, pushTab } = use(MegaTabsContext)!;

    const contextSources = useQuery({
        ...discoverContextsQuery(),
        placeholderData: []
    });

    const providers = useQuery({
        ...listKubeconfigProvidersQuery(),
        placeholderData: []
    });

    const providerInstances = useQuery({
        ...listKubeconfigProviderInstancesQuery(),
        placeholderData: []
    });

    const [addingFromProvider, setAddingFromProvider] = useState<KubeconfigProvider | null>(null);

    const instancesBySection = groupBySection(providerInstances.data!);

    const addMenu: MenuProps = {
        items: providers.data!.map(provider => ({ key: provider.name, label: provider.name })),
        onClick: ({ key }) => setAddingFromProvider(providers.data!.find(p => p.name === key) ?? null),
    };

    function openCluster(contextSource: KubeContextSource, title: string, target: '_self' | '_blank') {
        const meta = { title, icon: '🌍', keepAlive: true };
        const render = () => <ClusterView contextSource={contextSource} title={title} />;

        if (target === '_self') {
            replaceActiveTab(meta, render);
        } else {
            pushTab(meta, render);
        }
    }

    return (
        <div className={classes.welcomeContainer}>
            <h2>Your clusters</h2>
            <div className={classes.actions}>
                <Dropdown menu={addMenu} trigger={['click']} disabled={providers.data!.length === 0}>
                    <Button disabled={providers.data!.length === 0}>Add cluster from provider…</Button>
                </Dropdown>
            </div>
            <AddProviderInstanceModal provider={addingFromProvider} onClose={() => setAddingFromProvider(null)} />
            <div>
                {
                    Object.entries(contextSources.data!).map(([source, contextGroup]) => (
                        <div key={source}>
                            <h4>{source}</h4>
                            <div className={classes.clusterList}>
                                {
                                    contextGroup.contexts.map((contextSource, idx) => (
                                        <ClusterCardWithInfo key={idx}
                                            contextSource={contextSource}
                                            onConnect={() => replaceActiveTab(
                                                { title: capitalizeFirstLetter(contextSource.context), icon: '🌍', keepAlive: true },
                                                () => <ClusterView contextSource={contextSource} />
                                            )}
                                            onConnectNewTab={() => pushTab(
                                                { title: capitalizeFirstLetter(contextSource.context), icon: '🌍', keepAlive: true },
                                                () => <ClusterView contextSource={contextSource} />
                                            )}
                                        />
                                    ))
                                }
                            </div>
                        </div>
                    ))
                }
                {
                    [...instancesBySection.entries()].map(([section, instances]) => (
                        <div key={`provider-section:${section}`}>
                            <h4>{section}</h4>
                            <div className={classes.clusterList}>
                                {
                                    instances.map(instance => (
                                        <ProviderInstanceCard key={instance.id} instance={instance} onOpen={openCluster} />
                                    ))
                                }
                            </div>
                        </div>
                    ))
                }
            </div>
        </div>
    );
};

function groupBySection(instances: KubeconfigProviderInstance[]) {
    const groups = new Map<string, KubeconfigProviderInstance[]>();

    for (const instance of instances) {
        groups.set(instance.section, [...(groups.get(instance.section) ?? []), instance]);
    }

    return groups;
}

interface ProviderInstanceCardProps {
    instance: KubeconfigProviderInstance,
    onOpen: (contextSource: KubeContextSource, title: string, target: '_self' | '_blank') => void,
}

function ProviderInstanceCard({ instance, onOpen }: ProviderInstanceCardProps) {
    const { modal, message } = App.useApp();
    const queryClient = useQueryClient();
    const displayName = instance.title ?? instance.provider;

    const invalidateInstances = () => queryClient.invalidateQueries(listKubeconfigProviderInstancesQuery());

    const refresh = useMutation({
        mutationFn: () => refreshKubeconfigProviderInstance(instance.id),
        onSuccess: async (refreshed) => {
            await invalidateInstances();

            if (refreshed.error) {
                void message.error(`Refreshing ${displayName} failed: ${refreshed.error}`);
            } else {
                void message.success(`Refreshed ${refreshed.title ?? displayName}`);
            }
        },
        onError: (e) => void message.error(`Refreshing ${displayName} failed: ${String(e)}`),
    });

    const remove = useMutation({
        mutationFn: () => removeKubeconfigProviderInstance(instance.id),
        onSuccess: invalidateInstances,
        onError: (e) => void message.error(`Removing ${displayName} failed: ${String(e)}`),
    });

    const settingsMenu: MenuProps = {
        items: [
            { key: 'refresh', label: 'Refresh', disabled: refresh.isPending },
            { key: 'remove', label: 'Remove', danger: true },
        ],
        onClick: ({ key }) => {
            if (key === 'refresh') {
                refresh.mutate();
            } else if (key === 'remove') {
                void modal.confirm({
                    title: `Remove ${displayName}?`,
                    content: 'The values entered for this cluster will be deleted. Tabs that are open for it will stop working.',
                    okText: 'Remove',
                    okButtonProps: { danger: true },
                    onOk: () => remove.mutateAsync(),
                });
            }
        },
    };

    if (instance.contextSource === null) {
        return (
            <ClusterCard
                clusterName={displayName}
                clusterVersion="—"
                statusStrings={[instance.error ?? 'Unknown error']}
                settingsMenu={settingsMenu}
                error
            />
        );
    }

    const contextSource = instance.contextSource;

    return (
        <ClusterCardWithInfo
            contextSource={contextSource}
            title={displayName}
            onConnect={() => onOpen(contextSource, displayName, '_self')}
            onConnectNewTab={() => onOpen(contextSource, displayName, '_blank')}
            settingsMenu={settingsMenu}
        />
    );
}

interface ClusterCardWithInfoProps {
    contextSource: KubeContextSource,
    /** Defaults to the context name */
    title?: string,
    onConnect: () => void,
    onConnectNewTab: () => void,
    onSettingsClicked?: () => void,
    settingsMenu?: MenuProps,
}

function ClusterCardWithInfo({ contextSource, title, onConnect, onConnectNewTab, onSettingsClicked, settingsMenu }: ClusterCardWithInfoProps) {
    const ref = useRef(null);
    const visible = useIntersectionObserver(ref);

    const { data: version, isPending } = useQuery({
        ...getApiServerGitVersionQuery(contextSource),
        enabled: visible,
    });

    const versionString = isPending ? '…' : version ? version.gitVersion : '—';

    return (
        <ClusterCard ref={ref}
            clusterName={title ?? capitalizeFirstLetter(contextSource.context)}
            clusterVersion={versionString}
            onClick={onConnect}
            onAuxClick={onConnectNewTab}
            onSettingsClicked={onSettingsClicked}
            settingsMenu={settingsMenu}
        />
    );
}
