import { queryOptions } from "@tanstack/react-query";
import listKubeconfigProviderInstances from "../../api/listKubeconfigProviderInstances";

export default function listKubeconfigProviderInstancesQuery() {
    return queryOptions({
        queryKey: ['listKubeconfigProviderInstances'],
        queryFn: listKubeconfigProviderInstances,
    });
}
