import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { App, Button, Dropdown, MenuProps } from "antd";
import { use, useRef, useState } from "react";
import refreshKubeconfigProviderInstance from "../../api/refreshKubeconfigProviderInstance";
import removeKubeconfigProviderInstance from "../../api/removeKubeconfigProviderInstance";
import setBuiltinKubeconfigSourceEnabled from "../../api/setBuiltinKubeconfigSourceEnabled";
import ClusterCard from "../../components/ClusterCard";
import AddProviderInstanceModal from "../../containers/AddProviderInstanceModal";
import BuiltinSourcesModal from "../../containers/BuiltinSourcesModal";
import MegaTabsContext from "../../contexts/MegaTabs";
import { KubeContextSource } from "../../hooks/useContextDiscovery";
import useIntersectionObserver from "../../hooks/useIntersectionObserver";
import { KubeconfigProvider, KubeconfigProviderCluster, KubeconfigProviderInstance } from "../../model/scripting/kubeconfigProviders";
import getApiServerGitVersionQuery from "../../queries/getApiServerGitVersion";
import listBuiltinKubeconfigSourcesQuery from "../../queries/listBuiltinKubeconfigSources";
import listKubeconfigProviderInstancesQuery from "../../queries/listKubeconfigProviderInstances";
import listKubeconfigProvidersQuery from "../../queries/listKubeconfigProviders";
import { capitalizeFirstLetter } from "../../utils/strings";
import ClusterView from "../ClusterView";
import classes from './styles.module.css';

type OpenCluster = (contextSource: KubeContextSource, title: string, target: '_self' | '_blank') => void;

export default function Welcome() {
    const { replaceActiveTab, pushTab } = use(MegaTabsContext)!;

    const providers = useQuery({
        ...listKubeconfigProvidersQuery(),
        placeholderData: []
    });

    const providerInstances = useQuery({
        ...listKubeconfigProviderInstancesQuery(),
        placeholderData: []
    });

    const [addingFromProvider, setAddingFromProvider] = useState<KubeconfigProvider | null>(null);
    const [managingBuiltins, setManagingBuiltins] = useState(false);

    const sections = groupIntoSections(providerInstances.data!);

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
                <Button onClick={() => setManagingBuiltins(true)}>Built-in sources…</Button>
            </div>
            <AddProviderInstanceModal provider={addingFromProvider} onClose={() => setAddingFromProvider(null)} />
            <BuiltinSourcesModal open={managingBuiltins} onClose={() => setManagingBuiltins(false)} />
            <div>
                {
                    sections.map(section => (
                        <div key={section.key}>
                            <h4 className={classes.sectionHeading}>
                                {section.title}
                                {section.owner && <SectionActions instance={section.owner} />}
                            </h4>
                            <div className={classes.clusterList}>
                                {
                                    section.instances.map(instance => (
                                        <InstanceClusters key={instance.id} instance={instance} onOpen={openCluster} />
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

interface Section {
    key: string,
    title: string,
    /** The instance that has this section to itself, if any */
    owner: KubeconfigProviderInstance | null,
    instances: KubeconfigProviderInstance[],
}

/**
 * Instances that own their section (files, directories) get one each; instances of script
 * providers are grouped by their provider's section. Built-ins without clusters are left out.
 */
function groupIntoSections(instances: KubeconfigProviderInstance[]): Section[] {
    const sections = new Map<string, Section>();

    for (const instance of instances) {
        if (instance.builtin && instance.clusters.length === 0 && !instance.error) {
            continue;
        }

        if (instance.ownsSection) {
            sections.set(`instance:${instance.id}`, {
                key: `instance:${instance.id}`,
                title: instance.section,
                owner: instance,
                instances: [instance],
            });
            continue;
        }

        const key = `section:${instance.section}`;
        const section = sections.get(key) ?? { key, title: instance.section, owner: null, instances: [] };
        section.instances.push(instance);
        sections.set(key, section);
    }

    return [...sections.values()];
}

/** The name an instance is referred to by in menus and messages. */
function instanceDisplayName(instance: KubeconfigProviderInstance) {
    return instance.ownsSection
        ? instance.section
        : instance.clusters[0]?.title ?? instance.provider;
}

/** Refresh plus Remove, or Switch off for built-ins. */
function useInstanceMenu(instance: KubeconfigProviderInstance): MenuProps {
    const { modal, message } = App.useApp();
    const queryClient = useQueryClient();
    const displayName = instanceDisplayName(instance);

    const invalidateInstances = () => queryClient.invalidateQueries(listKubeconfigProviderInstancesQuery());

    const refresh = useMutation({
        mutationFn: () => refreshKubeconfigProviderInstance(instance.id),
        onSuccess: async (refreshed) => {
            await invalidateInstances();

            if (refreshed.error) {
                void message.error(`Refreshing ${displayName} failed: ${refreshed.error}`);
            } else {
                void message.success(`Refreshed ${instanceDisplayName(refreshed)}`);
            }
        },
        onError: (e) => void message.error(`Refreshing ${displayName} failed: ${String(e)}`),
    });

    const remove = useMutation({
        mutationFn: () => removeKubeconfigProviderInstance(instance.id),
        onSuccess: invalidateInstances,
        onError: (e) => void message.error(`Removing ${displayName} failed: ${String(e)}`),
    });

    const switchOff = useMutation({
        mutationFn: () => setBuiltinKubeconfigSourceEnabled(instance.id, false),
        onSuccess: () => Promise.all([
            invalidateInstances(),
            queryClient.invalidateQueries(listBuiltinKubeconfigSourcesQuery()),
        ]),
        onError: (e) => void message.error(`Switching off ${displayName} failed: ${String(e)}`),
    });

    const removeContent = instance.ownsSection
        ? 'Its clusters will no longer be listed. The kubeconfig files themselves are not touched.'
        : 'The values entered for this cluster will be deleted. Tabs that are open for it will stop working.';

    return {
        items: [
            { key: 'refresh', label: 'Refresh', disabled: refresh.isPending },
            instance.builtin
                ? { key: 'switch-off', label: 'Switch off', disabled: switchOff.isPending }
                : { key: 'remove', label: 'Remove', danger: true },
        ],
        onClick: ({ key }) => {
            if (key === 'refresh') {
                refresh.mutate();
            } else if (key === 'switch-off') {
                switchOff.mutate();
            } else if (key === 'remove') {
                void modal.confirm({
                    title: `Remove ${displayName}?`,
                    content: removeContent,
                    okText: 'Remove',
                    okButtonProps: { danger: true },
                    onOk: () => remove.mutateAsync(),
                });
            }
        },
    };
}

function SectionActions({ instance }: { instance: KubeconfigProviderInstance }) {
    const menu = useInstanceMenu(instance);

    return (
        <Dropdown menu={menu} trigger={['click']}>
            <button className={classes.sectionSettingsButton} aria-label={`Settings for ${instance.section}`}>⚙️</button>
        </Dropdown>
    );
}

interface InstanceClustersProps {
    instance: KubeconfigProviderInstance,
    onOpen: OpenCluster,
}

function InstanceClusters({ instance, onOpen }: InstanceClustersProps) {
    const menu = useInstanceMenu(instance);
    // Instances owning their section carry their actions in the section heading
    const settingsMenu = instance.ownsSection ? undefined : menu;

    if (instance.error) {
        return (
            <ClusterCard
                clusterName={instanceDisplayName(instance)}
                clusterVersion="—"
                statusStrings={[instance.error]}
                settingsMenu={settingsMenu}
                error
            />
        );
    }

    if (instance.clusters.length === 0) {
        return <p className={classes.empty}>No contexts found.</p>;
    }

    return instance.clusters.map((cluster, idx) => (
        <ProviderCluster key={idx} cluster={cluster} settingsMenu={settingsMenu} onOpen={onOpen} />
    ));
}

interface ProviderClusterProps {
    cluster: KubeconfigProviderCluster,
    settingsMenu?: MenuProps,
    onOpen: OpenCluster,
}

function ProviderCluster({ cluster, settingsMenu, onOpen }: ProviderClusterProps) {
    if (cluster.contextSource === null) {
        return (
            <ClusterCard
                clusterName={cluster.title ?? 'Unknown cluster'}
                clusterVersion="—"
                statusStrings={[cluster.error ?? 'Unknown error']}
                settingsMenu={settingsMenu}
                error
            />
        );
    }

    const contextSource = cluster.contextSource;
    const title = cluster.title ?? capitalizeFirstLetter(contextSource.context);

    return (
        <ClusterCardWithInfo
            contextSource={contextSource}
            title={title}
            onConnect={() => onOpen(contextSource, title, '_self')}
            onConnectNewTab={() => onOpen(contextSource, title, '_blank')}
            settingsMenu={settingsMenu}
        />
    );
}

interface ClusterCardWithInfoProps {
    contextSource: KubeContextSource,
    title: string,
    onConnect: () => void,
    onConnectNewTab: () => void,
    settingsMenu?: MenuProps,
}

function ClusterCardWithInfo({ contextSource, title, onConnect, onConnectNewTab, settingsMenu }: ClusterCardWithInfoProps) {
    const ref = useRef(null);
    const visible = useIntersectionObserver(ref);

    const { data: version, isPending } = useQuery({
        ...getApiServerGitVersionQuery(contextSource),
        enabled: visible,
    });

    const versionString = isPending ? '…' : version ? version.gitVersion : '—';

    return (
        <ClusterCard ref={ref}
            clusterName={title}
            clusterVersion={versionString}
            onClick={onConnect}
            onAuxClick={onConnectNewTab}
            settingsMenu={settingsMenu}
        />
    );
}
