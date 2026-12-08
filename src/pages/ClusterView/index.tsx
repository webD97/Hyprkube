import { EventCallback } from '@tauri-apps/api/event';
import { Splitter } from 'antd';
import { use, useCallback, useState } from 'react';
import { ErrorBoundary } from 'react-error-boundary';
import EmojiHint from '../../components/EmojiHint';
import RotatingSpinner from '../../components/RotatingSpinner';
import TabView from '../../components/TabView';
import { useTabs } from '../../components/TabView/hooks';
import ResourceListInspector, { NamespaceRequest } from '../../containers/ResourceListInspector';
import { MegaTabContext } from '../../contexts/MegaTab';
import MegaTabsContext from '../../contexts/MegaTabs';
import { DiscoveryResult, useClusterDiscovery } from '../../hooks/useClusterDiscovery';
import useClusterProfiles from '../../hooks/useClusterProfiles';
import { KubeContextSource } from '../../hooks/useContextDiscovery';
import { useTauriEventListener } from '../../hooks/useTauriEventListener';
import { Gvk } from '../../model/k8s';
import { capitalizeFirstLetter } from '../../utils/strings';
import Sidebar from './Sidebar';
import classes from './styles.module.css';

type FrontendTriggerPickGvk = { tabId: string, gvk: Gvk };
type FrontendTriggerPickNamespace = { tabId: string, namespace: string };

export interface ClusterViewProps {
    contextSource: KubeContextSource,
    /** Display name of the cluster; defaults to the context name */
    title?: string,
    preSelectedGvk?: Gvk,
    preSelectedNamespace?: string,
    preSelectedNamespaceLocked?: boolean
}

const ClusterView: React.FC<ClusterViewProps> = ({ contextSource, title, preSelectedGvk, preSelectedNamespace, preSelectedNamespaceLocked }) => {
    const clusterProfiles = useClusterProfiles();
    const [activeGvk, setActiveGvk] = useState<Gvk | undefined>(preSelectedGvk);
    const [bottomTabs, activeBottomTab, pushBottomTab, removeBottomTab, setActiveBottomTab] = useTabs();
    // undefined until the first resource has picked its namespace
    const [currentNamespace, setCurrentNamespace] = useState(preSelectedNamespace);
    const [namespaceRequest, setNamespaceRequest] = useState<NamespaceRequest | undefined>(
        preSelectedNamespace === undefined ? undefined : { namespace: preSelectedNamespace }
    );
    const [namespaceLocked, setNamespaceLocked] = useState(preSelectedNamespaceLocked ?? true);

    const { pushTab, switchTab } = use(MegaTabsContext)!;
    const { setMeta, tabIdentifier } = use(MegaTabContext)!;

    const onClusterDiscoveryStarted = useCallback(() => {
        setMeta(tabIdentifier, (meta) => ({ ...meta, icon: <RotatingSpinner reverse /> }));
    }, [setMeta, tabIdentifier]);

    const onClusterDiscoveryFinished = useCallback(() => {
        setMeta(tabIdentifier, (meta) => ({ ...meta, icon: '🌍' }));
    }, [setMeta, tabIdentifier]);

    const { discovery, lastError: discoveryError } = useClusterDiscovery(contextSource, {
        onStart: onClusterDiscoveryStarted,
        onFinished: onClusterDiscoveryFinished,
    });

    function updateTabMeta(gvk: Gvk, namespace: string | undefined) {
        setMeta(tabIdentifier, meta => ({ ...meta, subtitle: makeTabSubtitle(discovery, gvk, namespace) }));
    }

    function handleGvkChange(nextGvk: Gvk) {
        setActiveGvk(nextGvk);
        setNamespaceRequest(undefined);
        updateTabMeta(nextGvk, currentNamespace);
    }

    function handleNamespaceChange(nextNamespace: string) {
        setCurrentNamespace(nextNamespace);
        setNamespaceRequest(request => request?.namespace === nextNamespace ? request : undefined);
        updateTabMeta(activeGvk!, nextNamespace);
    }

    function handleGvkClick(gvk: Gvk, target: '_self' | '_blank') {
        if (target === '_self') {
            handleGvkChange(gvk);
        } else if (target === '_blank') {
            switchTab(
                pushTab(
                    { icon: '🌍', title: title ?? capitalizeFirstLetter(contextSource.context), subtitle: makeTabSubtitle(discovery, gvk, currentNamespace), keepAlive: true },
                    () => <ClusterView preSelectedNamespace={currentNamespace} preSelectedNamespaceLocked={namespaceLocked} contextSource={contextSource} title={title} preSelectedGvk={gvk} />
                )
            );
        }
    }

    const onTriggerPickGvk = useCallback<EventCallback<FrontendTriggerPickGvk>>((event) => {
        // Keep any pending namespace request: scripts may pick the namespace before the kind
        setActiveGvk(event.payload.gvk);
    }, []);

    // Not in ResourceListInspector: it remounts when a script also picks a kind and would lose the namespace
    const onTriggerPickNamespace = useCallback<EventCallback<FrontendTriggerPickNamespace>>((event) => {
        setNamespaceRequest({ namespace: event.payload.namespace });
    }, []);

    useTauriEventListener<FrontendTriggerPickGvk>('hyprkube:menu:resource:pick_gvk', tabIdentifier.toString(), onTriggerPickGvk);
    useTauriEventListener<FrontendTriggerPickNamespace>('hyprkube:menu:resource:pick_namespace', tabIdentifier.toString(), onTriggerPickNamespace);

    if (!clusterProfiles[0]?.[0]) {
        return null;
    }

    if (discoveryError !== undefined) {
        return <EmojiHint emoji="💩"><span style={{ color: 'red' }}>{discoveryError}</span></EmojiHint>
    }

    return (
        <Splitter orientation='horizontal' className={classes.clusterViewContainer}>
            <Splitter.Panel min="12.5%" max="30%" defaultSize="15%">
                <Sidebar
                    clusterProfile={clusterProfiles[0][0]}
                    discovery={discovery}
                    onGvkClicked={handleGvkClick}
                />
            </Splitter.Panel>
            <Splitter.Panel>
                <Splitter orientation='vertical'>
                    <Splitter.Panel className={classes.mainArea}>
                        <ErrorBoundary
                            fallbackRender={(context) => (
                                <div role="alert">
                                    <p>Something went wrong:</p>
                                    <pre style={{ color: "red" }}>{JSON.stringify(context, undefined, 2)}</pre>
                                </div>
                            )}
                        >
                            {
                                !activeGvk
                                    ? <EmojiHint emoji="👈">Select a resource to get started.</EmojiHint>
                                    : (
                                        <ResourceListInspector
                                            key={`${activeGvk.group}/${activeGvk.version}/${activeGvk.kind}`}
                                            discovery={discovery}
                                            gvk={activeGvk}
                                            preSelectedNamespace={namespaceRequest?.namespace ?? (namespaceLocked ? currentNamespace : undefined)}
                                            namespaceRequest={namespaceRequest}
                                            onNamespaceChanged={handleNamespaceChange}
                                            namespaceLocked={namespaceLocked}
                                            onNamespaceLockChanged={setNamespaceLocked}
                                            contextSource={contextSource}
                                            clusterProfile={clusterProfiles[0][0]}
                                            pushBottomTab={pushBottomTab}
                                        />
                                    )
                            }</ErrorBoundary>
                    </Splitter.Panel>
                    {
                        (bottomTabs.length > 0) && (
                            <>
                                <Splitter.Panel defaultSize="65%">
                                    <section className={classes.bottomPanel}>
                                        <TabView
                                            activeTab={activeBottomTab}
                                            onCloseClicked={(idx) => removeBottomTab(idx)}
                                            setActiveTab={setActiveBottomTab}
                                        >
                                            {bottomTabs}
                                        </TabView>
                                    </section>
                                </Splitter.Panel>
                            </>
                        )
                    }
                </Splitter>
            </Splitter.Panel >
        </Splitter >
    )
}

function makeTabSubtitle(discovery: DiscoveryResult, gvk: Gvk, namespace: string | undefined) {
    if (findResourceScope(discovery, gvk) === 'namespaced') {
        return `${gvk.kind}${namespace ? ` (${namespace})` : ''}`;
    }
    return `${gvk.kind}`;
}

function findResourceScope(discovery: DiscoveryResult, gvk: Gvk) {
    return discovery.gvks[gvk.group]?.kinds.find(resource => resource.kind === gvk.kind)?.scope || 'namespaced';
}

export default ClusterView;
